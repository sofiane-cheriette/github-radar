mod analyze_llm;
mod cli;
mod fetch_github;
mod match_projects;
mod models;
mod render_pdf;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use clap::Parser;
use serde::Serialize;

use crate::analyze_llm::{analyze_repo, LlmMode};
use crate::cli::{Cli, Commands};
use crate::fetch_github::{
    normalize_github_url, sanitize_untrusted, truncate_utf8, GitHubClient, README_CHAR_LIMIT,
};
use crate::models::{now_iso, CategoriesConfig, InboxItem, QueueStatus};
use crate::render_pdf::{export_pdf, pdf_command_template, program_available};

const CONFIG_PATH: &str = "config/categories.json";
const PROMPT_PATH: &str = "prompts/analyze_repo.txt";
const INBOX_PATH: &str = "data/inbox.jsonl";
const REPOS_DIR: &str = "data/repos";
const QUARANTINE_DIR: &str = "data/quarantine";

fn main() {
    if let Err(err) = run() {
        eprintln!("Erreur: {err:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Add { url } => cmd_add(&url),
        Commands::Run { limit } => cmd_run(limit, cli.mock),
        Commands::Export { all } => cmd_export(all),
        Commands::Doctor => cmd_doctor(),
    }
}

// ---------------------------------------------------------------------------
// File d'attente (data/inbox.jsonl)
// ---------------------------------------------------------------------------

fn load_inbox() -> Result<Vec<InboxItem>> {
    let path = Path::new(INBOX_PATH);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(path).with_context(|| format!("lecture {}", path.display()))?;
    let mut items = Vec::new();
    for (index, line) in raw.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let item: InboxItem = serde_json::from_str(line)
            .with_context(|| format!("ligne {} invalide dans {}", index + 1, INBOX_PATH))?;
        items.push(item);
    }
    Ok(items)
}

fn save_inbox(items: &[InboxItem]) -> Result<()> {
    let path = Path::new(INBOX_PATH);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("création {}", parent.display()))?;
    }
    let mut out = String::new();
    for item in items {
        out.push_str(&serde_json::to_string(item).context("sérialisation de la file")?);
        out.push('\n');
    }
    let tmp = path.with_extension("jsonl.tmp");
    fs::write(&tmp, out.as_bytes()).with_context(|| format!("écriture {}", tmp.display()))?;
    // Windows refuse rename() si la destination existe : on remplace explicitement.
    if path.exists() {
        fs::remove_file(path).with_context(|| format!("remplacement {}", path.display()))?;
    }
    fs::rename(&tmp, path).with_context(|| format!("remplacement {}", path.display()))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// radar add <url>
// ---------------------------------------------------------------------------

fn cmd_add(url: &str) -> Result<()> {
    let (owner, repo) = normalize_github_url(url)?;
    let mut items = load_inbox()?;
    let key = format!("{}/{}", owner.to_lowercase(), repo.to_lowercase());

    if let Some(existing) = items.iter().find(|it| {
        format!("{}/{}", it.owner.to_lowercase(), it.repo.to_lowercase()) == key
    }) {
        println!(
            "Déjà dans la file : {}/{} (statut : {}). Rien ajouté.",
            existing.owner,
            existing.repo,
            existing.status.label()
        );
        return Ok(());
    }

    let html_url = format!("https://github.com/{owner}/{repo}");
    items.push(InboxItem {
        url: html_url,
        owner: owner.clone(),
        repo: repo.clone(),
        added_at: now_iso(),
        status: QueueStatus::Pending,
        updated_at: None,
        folder: None,
        error: None,
    });
    save_inbox(&items)?;
    let pending = items
        .iter()
        .filter(|it| it.status == QueueStatus::Pending)
        .count();
    println!("Ajouté : {owner}/{repo} → {INBOX_PATH} ({pending} en attente)");
    Ok(())
}

// ---------------------------------------------------------------------------
// radar run --limit <n> [--mock]
// ---------------------------------------------------------------------------

enum ProcessOutcome {
    Analyzed {
        folder: String,
        fiche_path: PathBuf,
    },
    Quarantined {
        message: String,
    },
}

fn cmd_run(limit: usize, mock: bool) -> Result<()> {
    if limit == 0 {
        println!("--limit 0 : rien à faire.");
        return Ok(());
    }

    let cfg = CategoriesConfig::load(Path::new(CONFIG_PATH))?;
    let prompt_template =
        fs::read_to_string(PROMPT_PATH).with_context(|| format!("lecture {PROMPT_PATH}"))?;
    let mode = LlmMode::from_env(mock)?;
    let client = GitHubClient::new()?;

    let mut items = load_inbox()?;
    let pending: Vec<usize> = items
        .iter()
        .enumerate()
        .filter(|(_, it)| it.status == QueueStatus::Pending)
        .map(|(i, _)| i)
        .collect();
    if pending.is_empty() {
        println!("File vide : aucune entrée en attente. Utilise 'radar add <url>'.");
        return Ok(());
    }
    let to_process: Vec<usize> = pending.into_iter().take(limit).collect();

    println!("Mode d'analyse : {}", mode.label());
    println!("Traitement de {} entrée(s) en attente...", to_process.len());

    let mut ok_count = 0u32;
    let mut quarantine_count = 0u32;
    let mut failed_count = 0u32;

    for index in to_process {
        let owner = items[index].owner.clone();
        let repo = items[index].repo.clone();
        println!("\n→ {owner}/{repo}");

        match process_one(&owner, &repo, &client, &mode, &prompt_template, &cfg) {
            Ok(ProcessOutcome::Analyzed { folder, fiche_path }) => {
                ok_count += 1;
                items[index].status = QueueStatus::Done;
                items[index].folder = Some(folder.clone());
                items[index].error = None;
                items[index].updated_at = Some(now_iso());
                save_inbox(&items)?;
                println!("  OK → dossier '{folder}' (fiche : {})", fiche_path.display());
            }
            Ok(ProcessOutcome::Quarantined { message }) => {
                quarantine_count += 1;
                items[index].status = QueueStatus::Quarantined;
                items[index].error = Some(message.clone());
                items[index].updated_at = Some(now_iso());
                save_inbox(&items)?;
                println!("  QUARANTAINE → {message}");
            }
            Err(err) => {
                failed_count += 1;
                let message = format!("{err:#}");
                items[index].status = QueueStatus::Failed;
                items[index].error = Some(message.clone());
                items[index].updated_at = Some(now_iso());
                save_inbox(&items)?;
                println!("  ÉCHEC → {message}");
            }
        }
    }

    println!(
        "\nRésumé : {ok_count} analysé(s), {quarantine_count} en quarantaine, {failed_count} en échec."
    );
    Ok(())
}

fn process_one(
    owner: &str,
    repo: &str,
    client: &GitHubClient,
    mode: &LlmMode,
    prompt_template: &str,
    cfg: &CategoriesConfig,
) -> Result<ProcessOutcome> {
    let meta = client
        .fetch_meta(owner, repo)
        .with_context(|| format!("récupération des métadonnées de {owner}/{repo}"))?;
    let readme_raw = client
        .fetch_readme(owner, repo)
        .with_context(|| format!("récupération du README de {owner}/{repo}"))?;

    let readme_truncated = truncate_utf8(&readme_raw, README_CHAR_LIMIT);
    let (readme_clean, security_flags) = sanitize_untrusted(&readme_truncated);
    if !security_flags.is_empty() {
        println!(
            "  Sécurité : {} signal(aux) détecté(s) : {}",
            security_flags.len(),
            security_flags.join(" | ")
        );
    }

    match analyze_repo(mode, prompt_template, &meta, &readme_clean, &security_flags, cfg) {
        Ok(analysis) => {
            let dir = repo_artifact_dir(&analysis.folder, owner, repo);
            fs::create_dir_all(&dir).with_context(|| format!("création {}", dir.display()))?;

            write_json(&dir.join("raw_meta.json"), &meta)?;
            write_json(&dir.join("analysis.json"), &analysis)?;

            let markdown = analysis.render_markdown(&meta);
            let fiche = dir.join("fiche.md");
            fs::write(&fiche, markdown).with_context(|| format!("écriture {}", fiche.display()))?;

            match_projects::dry_run(&analysis, cfg)?;

            Ok(ProcessOutcome::Analyzed {
                folder: analysis.folder,
                fiche_path: fiche,
            })
        }
        Err(err) => {
            let qdir = Path::new(QUARANTINE_DIR);
            fs::create_dir_all(qdir).with_context(|| format!("création {}", qdir.display()))?;
            let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
            let path = qdir.join(format!(
                "{}__{}__{}.json",
                owner.to_lowercase(),
                repo.to_lowercase(),
                stamp
            ));
            let readme_excerpt: String = readme_truncated.chars().take(4000).collect();
            let record = serde_json::json!({
                "owner": owner,
                "repo": repo,
                "quarantined_at": now_iso(),
                "error": err.message,
                "raw_model_outputs": err.raw_outputs,
                "security_flags": security_flags,
                "meta": meta,
                "readme_excerpt": readme_excerpt,
            });
            write_json(&path, &record)?;
            Ok(ProcessOutcome::Quarantined {
                message: format!("{} (détail : {})", err.message, path.display()),
            })
        }
    }
}

fn repo_artifact_dir(folder: &str, owner: &str, repo: &str) -> PathBuf {
    Path::new(REPOS_DIR)
        .join(folder)
        .join(format!("{}__{}", owner.to_lowercase(), repo.to_lowercase()))
}

fn write_json<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<()> {
    let text = serde_json::to_string_pretty(value).context("sérialisation JSON")?;
    fs::write(path, text).with_context(|| format!("écriture {}", path.display()))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// radar export --all
// ---------------------------------------------------------------------------

fn cmd_export(all: bool) -> Result<()> {
    if !all {
        bail!("Option requise : --all (exemple : radar export --all)");
    }
    let root = Path::new(REPOS_DIR);
    if !root.exists() {
        println!("Aucun artefact : {REPOS_DIR} n'existe pas. Lance d'abord 'radar run'.");
        return Ok(());
    }

    let mut fiches: Vec<PathBuf> = Vec::new();
    for folder_entry in fs::read_dir(root).with_context(|| format!("lecture {}", root.display()))? {
        let folder_entry = folder_entry?;
        if !folder_entry.path().is_dir() {
            continue;
        }
        for repo_entry in fs::read_dir(folder_entry.path())? {
            let repo_entry = repo_entry?;
            let fiche = repo_entry.path().join("fiche.md");
            if fiche.is_file() {
                fiches.push(fiche);
            }
        }
    }
    fiches.sort();
    if fiches.is_empty() {
        println!("Aucune fiche.md trouvée sous {REPOS_DIR}.");
        return Ok(());
    }

    println!(
        "Outil PDF : {} (variable RADAR_PDF_CMD)",
        pdf_command_template()
    );
    let mut ok = 0u32;
    let mut failed = 0u32;
    for fiche in &fiches {
        match export_pdf(fiche) {
            Ok(pdf) => {
                ok += 1;
                println!("  PDF OK    {} → {}", fiche.display(), pdf.display());
            }
            Err(err) => {
                failed += 1;
                println!("  PDF ÉCHEC {} : {err}", fiche.display());
            }
        }
    }
    println!(
        "\nRésumé export : {ok} PDF généré(s), {failed} échec(s). Les fiches Markdown restent la source de vérité."
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// radar doctor
// ---------------------------------------------------------------------------

fn cmd_doctor() -> Result<()> {
    println!("github-radar doctor");
    println!("-------------------");
    let mut warnings = 0u32;

    match CategoriesConfig::load(Path::new(CONFIG_PATH)) {
        Ok(cfg) => println!(
            "[OK]   {CONFIG_PATH} : {} catégorie(s), repli '{}'",
            cfg.categories.len(),
            cfg.fallback_folder()
        ),
        Err(err) => {
            warnings += 1;
            println!("[WARN] {CONFIG_PATH} : {err:#}");
        }
    }

    if Path::new(PROMPT_PATH).is_file() {
        println!("[OK]   {PROMPT_PATH} présent");
    } else {
        warnings += 1;
        println!("[WARN] {PROMPT_PATH} manquant");
    }

    for dir in ["data", REPOS_DIR, QUARANTINE_DIR] {
        match fs::create_dir_all(dir) {
            Ok(_) => println!("[OK]   dossier {dir} accessible en écriture"),
            Err(err) => {
                warnings += 1;
                println!("[WARN] dossier {dir} : {err}");
            }
        }
    }

    match load_inbox() {
        Ok(items) => {
            let pending = items
                .iter()
                .filter(|it| it.status == QueueStatus::Pending)
                .count();
            println!(
                "[INFO] {INBOX_PATH} : {} entrée(s), {pending} en attente",
                items.len()
            );
        }
        Err(err) => {
            warnings += 1;
            println!("[WARN] {INBOX_PATH} : {err:#}");
        }
    }

    if std::env::var("GITHUB_TOKEN")
        .map(|t| !t.trim().is_empty())
        .unwrap_or(false)
    {
        println!("[OK]   GITHUB_TOKEN défini (quota API plus élevé)");
    } else {
        println!("[INFO] GITHUB_TOKEN non défini (quota API GitHub limité, 60 req/h non authentifiées)");
    }

    match LlmMode::from_env(false) {
        Ok(mode) => println!("[OK]   mode LLM par défaut : {}", mode.label()),
        Err(_) => println!(
            "[INFO] aucun LLM configuré : utilise --mock, ou définis OPENAI_API_KEY, ou OMNIRADAR_LLM_CMD"
        ),
    }
    if std::env::var("OMNIRADAR_LLM_CMD")
        .map(|t| !t.trim().is_empty())
        .unwrap_or(false)
    {
        println!("[OK]   OMNIRADAR_LLM_CMD défini (hook CLI/FreeBuff actif)");
    }
    if let Ok(base) = std::env::var("OPENAI_BASE_URL") {
        println!("[INFO] OPENAI_BASE_URL={base}");
    }
    if let Ok(model) = std::env::var("OPENAI_MODEL") {
        println!("[INFO] OPENAI_MODEL={model}");
    }

    let (template, available) = program_available();
    if available {
        println!("[OK]   outil PDF disponible : {template}");
    } else {
        println!(
            "[INFO] outil PDF non détecté ({template}) — export PDF indisponible, Markdown OK (définis RADAR_PDF_CMD)"
        );
    }

    println!("-------------------");
    if warnings == 0 {
        println!("Aucun problème bloquant détecté.");
    } else {
        println!("{warnings} avertissement(s) à corriger.");
    }
    Ok(())
}
