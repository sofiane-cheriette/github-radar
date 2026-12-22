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
use crate::cli::{Cli, Commands, RetryStatus};
use crate::fetch_github::{
    normalize_github_url, sanitize_untrusted, split_full_name, truncate_utf8, GitHubClient,
    README_CHAR_LIMIT,
};
use crate::models::{now_iso, AnalysisSource, CategoriesConfig, InboxItem, QueueStatus};
use crate::render_pdf::{export_pdf, pdf_command_template, program_available};

const CONFIG_PATH: &str = "config/categories.json";
const PROMPT_PATH: &str = "prompts/analyze_repo.txt";
const INBOX_PATH: &str = "data/inbox.jsonl";
const REPOS_DIR: &str = "data/repos";
const QUARANTINE_DIR: &str = "data/quarantine";
const ERROR_CHAR_LIMIT: usize = 1000;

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
        Commands::Run { limit, folder } => cmd_run(limit, cli.mock, folder.as_deref()),
        Commands::Retry { status } => cmd_retry(status),
        Commands::SuggestReadme { readme, top } => cmd_suggest_readme(&readme, top),
        Commands::Export { all } => cmd_export(all),
        Commands::Doctor => cmd_doctor(),
    }
}

// ---------------------------------------------------------------------------
// File d'attente (data/inbox.jsonl)
// ---------------------------------------------------------------------------

/// Décode un texte (file ou README) : retire le BOM UTF-8 et tolère un fichier
/// hérité en Windows-1252 / Latin-1 (accents mal réencodés par un autre outil).
fn decode_text_bytes(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|&b| decode_windows_1252_byte(b)).collect(),
    }
}

fn decode_windows_1252_byte(b: u8) -> char {
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}',
        '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];
    match b {
        0x80..=0x9F => HIGH[(b - 0x80) as usize],
        _ => b as char,
    }
}

/// Nettoie un message d'erreur avant stockage : UTF-8 garanti, une seule ligne,
/// longueur plafonnée pour ne pas polluer la file.
fn clean_error_message(message: &str) -> String {
    let single_line: String = message
        .chars()
        .map(|c| match c {
            '\r' | '\n' | '\t' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let trimmed = single_line.split_whitespace().collect::<Vec<_>>().join(" ");
    if trimmed.chars().count() <= ERROR_CHAR_LIMIT {
        trimmed
    } else {
        let mut cut: String = trimmed.chars().take(ERROR_CHAR_LIMIT).collect();
        cut.push_str(" [...]");
        cut
    }
}

fn load_inbox() -> Result<Vec<InboxItem>> {
    let path = Path::new(INBOX_PATH);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let bytes = fs::read(path).with_context(|| format!("lecture {}", path.display()))?;
    let raw = decode_text_bytes(&bytes);
    let mut items = Vec::new();
    for (index, line) in raw.lines().enumerate() {
        // Un ancien fichier peut contenir un BOM au milieu d'une ligne mal réécrite.
        let line = line.trim().trim_start_matches('\u{FEFF}').trim();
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
    // Écriture UTF-8 sans BOM, une ligne JSON par entrée.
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

    // Dédoublonnage sur le nom canonique s'il est connu, sinon sur owner/repo.
    if let Some(existing) = items.iter().find(|it| it.dedup_key() == key) {
        println!(
            "Déjà dans la file : {} (statut : {}). Rien ajouté.",
            existing
                .canonical_full_name
                .clone()
                .unwrap_or_else(|| format!("{}/{}", existing.owner, existing.repo)),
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
        canonical_full_name: None,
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
// radar retry --status <failed|quarantined|all>
// ---------------------------------------------------------------------------

fn cmd_retry(status: RetryStatus) -> Result<()> {
    let mut items = load_inbox()?;
    let selected = |s: QueueStatus| match status {
        RetryStatus::Failed => s == QueueStatus::Failed,
        RetryStatus::Quarantined => s == QueueStatus::Quarantined,
        RetryStatus::All => s == QueueStatus::Failed || s == QueueStatus::Quarantined,
    };

    let now = now_iso();
    let mut count = 0u32;
    for item in items.iter_mut() {
        if selected(item.status) {
            let previous = item.status.label();
            item.status = QueueStatus::Pending;
            item.error = None;
            item.folder = None;
            item.updated_at = Some(now.clone());
            println!(
                "  remise en attente : {} (était : {previous})",
                item.canonical_full_name
                    .clone()
                    .unwrap_or_else(|| format!("{}/{}", item.owner, item.repo))
            );
            count += 1;
        }
    }

    if count == 0 {
        println!(
            "Aucune entrée à remettre en attente (statut demandé : {}).",
            status.label()
        );
        return Ok(());
    }
    save_inbox(&items)?;
    let pending = items
        .iter()
        .filter(|it| it.status == QueueStatus::Pending)
        .count();
    println!(
        "{} entrée(s) remise(s) en attente (statut : {}) → {INBOX_PATH} ({pending} en attente).",
        count,
        status.label()
    );
    println!("Lance 'radar run --limit <n>' pour les retraiter.");
    Ok(())
}

// ---------------------------------------------------------------------------
// radar run --limit <n> [--folder <name>] [--mock]
// ---------------------------------------------------------------------------

enum ProcessOutcome {
    Analyzed {
        folder: String,
        fiche_path: PathBuf,
        canonical_full_name: String,
        analysis_source: AnalysisSource,
    },
    Duplicate {
        canonical_full_name: String,
        existing_label: String,
        folder: Option<String>,
    },
    Quarantined {
        message: String,
        canonical_full_name: String,
    },
}

fn cmd_run(limit: usize, mock: bool, force_folder: Option<&str>) -> Result<()> {
    if limit == 0 {
        println!("--limit 0 : rien à faire.");
        return Ok(());
    }

    let cfg = CategoriesConfig::load(Path::new(CONFIG_PATH))?;
    if let Some(folder) = force_folder {
        if !cfg.contains(folder) {
            let known: Vec<&str> = cfg.categories.iter().map(|c| c.id.as_str()).collect();
            bail!(
                "dossier '{}' inconnu dans {} : valeurs possibles : {}",
                folder,
                CONFIG_PATH,
                known.join(", ")
            );
        }
    }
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
    if let Some(folder) = force_folder {
        println!("Dossier forcé : {folder}");
    }
    println!("Source enregistrée : {}", mode.analysis_source().label());
    println!("Traitement de {} entrée(s) en attente...", to_process.len());

    let mut ok_count = 0u32;
    let mut duplicate_count = 0u32;
    let mut quarantine_count = 0u32;
    let mut failed_count = 0u32;

    for index in to_process {
        let owner = items[index].owner.clone();
        let repo = items[index].repo.clone();
        println!("\n→ {owner}/{repo}");

        match process_one(
            &items,
            index,
            &client,
            &mode,
            &prompt_template,
            &cfg,
            force_folder,
        ) {
            Ok(ProcessOutcome::Analyzed {
                folder,
                fiche_path,
                canonical_full_name,
                analysis_source,
            }) => {
                ok_count += 1;
                apply_canonical_name(&mut items[index], &canonical_full_name);
                items[index].status = QueueStatus::Done;
                items[index].folder = Some(folder.clone());
                items[index].error = None;
                items[index].updated_at = Some(now_iso());
                save_inbox(&items)?;
                println!(
                    "  OK → dossier '{folder}' [source: {}] (fiche : {})",
                    analysis_source.label(),
                    fiche_path.display()
                );
            }
            Ok(ProcessOutcome::Duplicate {
                canonical_full_name,
                existing_label,
                folder,
            }) => {
                duplicate_count += 1;
                apply_canonical_name(&mut items[index], &canonical_full_name);
                items[index].status = QueueStatus::Done;
                items[index].folder = folder;
                items[index].error = None;
                items[index].updated_at = Some(now_iso());
                save_inbox(&items)?;
                println!(
                    "  DOUBLON → {canonical_full_name} déjà analysé (entrée existante : {existing_label}). Pas de nouvelle analyse."
                );
            }
            Ok(ProcessOutcome::Quarantined {
                message,
                canonical_full_name,
            }) => {
                quarantine_count += 1;
                apply_canonical_name(&mut items[index], &canonical_full_name);
                items[index].status = QueueStatus::Quarantined;
                items[index].error = Some(clean_error_message(&message));
                items[index].updated_at = Some(now_iso());
                save_inbox(&items)?;
                println!("  QUARANTAINE → {message}");
            }
            Err(err) => {
                failed_count += 1;
                let message = clean_error_message(&format!("{err:#}"));
                items[index].status = QueueStatus::Failed;
                items[index].error = Some(message.clone());
                items[index].updated_at = Some(now_iso());
                save_inbox(&items)?;
                println!("  ÉCHEC → {message}");
            }
        }
    }

    println!(
        "\nRésumé : {ok_count} analysé(s), {duplicate_count} doublon(s) ignoré(s), {quarantine_count} en quarantaine, {failed_count} en échec."
    );
    if duplicate_count > 0 {
        println!("Doublon = dépôt déjà analysé sous son nom canonique (renommage ou redirection GitHub).");
    }
    Ok(())
}

/// Aligne l'entrée de la file sur le nom canonique renvoyé par GitHub.
fn apply_canonical_name(item: &mut InboxItem, canonical_full_name: &str) {
    if let Some((owner, repo)) = split_full_name(canonical_full_name) {
        item.owner = owner;
        item.repo = repo;
        item.url = format!("https://github.com/{canonical_full_name}");
    }
    item.canonical_full_name = Some(canonical_full_name.to_string());
}

fn process_one(
    items: &[InboxItem],
    index: usize,
    client: &GitHubClient,
    mode: &LlmMode,
    prompt_template: &str,
    cfg: &CategoriesConfig,
    force_folder: Option<&str>,
) -> Result<ProcessOutcome> {
    let requested_owner = items[index].owner.clone();
    let requested_repo = items[index].repo.clone();

    let meta = client
        .fetch_meta(&requested_owner, &requested_repo)
        .with_context(|| {
            format!("récupération des métadonnées de {requested_owner}/{requested_repo}")
        })?;

    // Nom canonique : GitHub suit les redirections et renvoie le nom actuel.
    let canonical_full_name = meta.full_name.clone();
    let canonical_key = canonical_full_name.to_lowercase();
    let owner = meta.owner.clone();
    let repo = meta.repo.clone();
    if canonical_key != format!("{requested_owner}/{requested_repo}").to_lowercase() {
        println!("  Nom canonique : {canonical_full_name} (demandé : {requested_owner}/{requested_repo})");
    }

    // Dédoublonnage après renommage/redirection : une autre entrée analysée porte déjà ce nom.
    for (other_index, other) in items.iter().enumerate() {
        if other_index == index || other.status != QueueStatus::Done {
            continue;
        }
        if other.dedup_key() == canonical_key {
            let existing_label = other
                .canonical_full_name
                .clone()
                .unwrap_or_else(|| format!("{}/{}", other.owner, other.repo));
            return Ok(ProcessOutcome::Duplicate {
                canonical_full_name,
                existing_label,
                folder: other.folder.clone(),
            });
        }
    }

    let readme_raw = client
        .fetch_readme(&owner, &repo)
        .with_context(|| format!("récupération du README de {canonical_full_name}"))?;

    let readme_truncated = truncate_utf8(&readme_raw, README_CHAR_LIMIT);
    let (readme_clean, security_flags) = sanitize_untrusted(&readme_truncated);
    if !security_flags.is_empty() {
        println!(
            "  Sécurité : {} signal(aux) détecté(s) : {}",
            security_flags.len(),
            security_flags.join(" | ")
        );
    }

    match analyze_repo(
        mode,
        prompt_template,
        &meta,
        &readme_clean,
        &security_flags,
        cfg,
    ) {
        Ok(mut analysis) => {
            if let Some(folder) = force_folder {
                if analysis.folder != folder {
                    analysis.missing_info.push(format!(
                        "dossier '{}' remplacé par '{}' (option --folder)",
                        analysis.folder, folder
                    ));
                    analysis.folder = folder.to_string();
                }
            }

            // Matching local : lit uniquement config/projects.local.json.
            // Les projets ne sont jamais transmis au LLM ni inclus dans le prompt.
            let loaded_projects = match_projects::load_local_projects();
            if let Some(note) = loaded_projects.notice_fr() {
                println!("  [match_projects] {note}");
            }
            let matches = match_projects::match_analysis(
                &analysis,
                meta.language.as_deref(),
                &loaded_projects,
                match_projects::DEFAULT_TOP_N,
            );
            if !matches.is_empty() {
                println!(
                    "  [match_projects] {} projet(s) local(aux) proche(s) :",
                    matches.len()
                );
                for m in &matches {
                    println!(
                        "    - {} (score {}/100) : {}",
                        m.name,
                        m.score,
                        m.reasons.join(" ; ")
                    );
                }
            } else if !loaded_projects.is_empty() {
                println!("  [match_projects] aucune correspondance avec les projets locaux");
            }
            analysis.project_matches = matches;

            let dir = repo_artifact_dir(&analysis.folder, &owner, &repo);
            fs::create_dir_all(&dir).with_context(|| format!("création {}", dir.display()))?;

            write_json(&dir.join("raw_meta.json"), &meta)?;
            write_json(&dir.join("analysis.json"), &analysis)?;

            let markdown = analysis.render_markdown(&meta);
            let fiche = dir.join("fiche.md");
            fs::write(&fiche, markdown).with_context(|| format!("écriture {}", fiche.display()))?;

            Ok(ProcessOutcome::Analyzed {
                folder: analysis.folder,
                fiche_path: fiche,
                canonical_full_name,
                analysis_source: analysis.analysis_source,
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
                "canonical_full_name": canonical_full_name,
                "quarantined_at": now_iso(),
                "analysis_source": mode.analysis_source(),
                "error": clean_error_message(&err.message),
                "raw_model_outputs": err.raw_outputs,
                "security_flags": security_flags,
                "meta": meta,
                "readme_excerpt": readme_excerpt,
            });
            write_json(&path, &record)?;
            Ok(ProcessOutcome::Quarantined {
                message: format!("{} (détail : {})", err.message, path.display()),
                canonical_full_name,
            })
        }
    }
}

fn repo_artifact_dir(folder: &str, owner: &str, repo: &str) -> PathBuf {
    Path::new(REPOS_DIR).join(folder).join(format!(
        "{}__{}",
        owner.to_lowercase(),
        repo.to_lowercase()
    ))
}

fn write_json<T: Serialize + ?Sized>(path: &Path, value: &T) -> Result<()> {
    let text = serde_json::to_string_pretty(value).context("sérialisation JSON")?;
    fs::write(path, text).with_context(|| format!("écriture {}", path.display()))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// radar suggest-readme <chemin> [--top N]
// ---------------------------------------------------------------------------

/// Analyse légère d'un README isolé : lecture du seul fichier fourni, aucun appel
/// réseau, aucune écriture, `data/inbox.jsonl` non touché.
fn cmd_suggest_readme(readme_path: &Path, top: usize) -> Result<()> {
    if !readme_path.is_file() {
        bail!("README introuvable : {}", readme_path.display());
    }
    let bytes =
        fs::read(readme_path).with_context(|| format!("lecture {}", readme_path.display()))?;
    let raw = decode_text_bytes(&bytes);
    let cfg = CategoriesConfig::load(Path::new(CONFIG_PATH))?;
    let loaded = match_projects::load_local_projects();
    let suggestion = match_projects::suggest_from_readme(&raw, &cfg, &loaded, top);

    println!(
        "README analysé localement (README-only, aucun envoi réseau, inbox.jsonl non modifié) : {}",
        readme_path.display()
    );
    if !suggestion.security_flags.is_empty() {
        println!(
            "Sécurité : {} signal(aux) détecté(s) : {}",
            suggestion.security_flags.len(),
            suggestion.security_flags.join(" | ")
        );
    }
    println!(
        "Catégorie proposée : {} ({})",
        suggestion.folder, suggestion.folder_label
    );
    if !suggestion.matched_keywords.is_empty() {
        println!("  mots-clés : {}", suggestion.matched_keywords.join(", "));
    }
    println!(
        "Tags proposés : {}",
        if suggestion.tags.is_empty() {
            "Non précisé".to_string()
        } else {
            suggestion.tags.join(", ")
        }
    );
    println!(
        "Stack détectée : {}",
        if suggestion.stack.is_empty() {
            "Non précisé".to_string()
        } else {
            suggestion.stack.join(", ")
        }
    );
    match &suggestion.projects_notice {
        Some(note) => println!("Matching local : {note}"),
        None if suggestion.matches.is_empty() => {
            println!("Matching local : aucune correspondance (score > 0)")
        }
        None => {
            println!("Matching local — {} projet(s) :", suggestion.matches.len());
            for m in &suggestion.matches {
                println!("  - {} (score {}/100)", m.name, m.score);
                for reason in &m.reasons {
                    println!("      · {reason}");
                }
            }
        }
    }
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

    let loaded_projects = match_projects::load_local_projects();
    match &loaded_projects.origin {
        match_projects::ProjectsOrigin::Local { path, count } => println!(
            "[OK]   {path} : {count} projet(s) — matching local actif (jamais envoyé au LLM)"
        ),
        match_projects::ProjectsOrigin::Missing { path } => println!(
            "[INFO] {path} absent : matching local ignoré (copier {} vers {path})",
            match_projects::PROJECTS_EXAMPLE_PATH
        ),
        match_projects::ProjectsOrigin::Empty { path } => {
            println!("[INFO] {path} ne contient aucun projet : matching local ignoré")
        }
        match_projects::ProjectsOrigin::Invalid { path, error } => {
            warnings += 1;
            println!("[WARN] {path} illisible ({error}) : matching local ignoré");
        }
    }

    match load_inbox() {
        Ok(items) => {
            let count = |status: QueueStatus| items.iter().filter(|it| it.status == status).count();
            let pending = count(QueueStatus::Pending);
            let done = count(QueueStatus::Done);
            let failed = count(QueueStatus::Failed);
            let quarantined = count(QueueStatus::Quarantined);
            println!(
                "[INFO] {INBOX_PATH} : {} entrée(s), {pending} en attente, {done} analysée(s), {failed} en échec, {quarantined} en quarantaine",
                items.len()
            );
            if failed + quarantined > 0 {
                println!(
                    "[INFO] reprise possible : radar retry --status failed | quarantined | all"
                );
            }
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
        println!(
            "[INFO] GITHUB_TOKEN non défini (quota API GitHub limité, 60 req/h non authentifiées)"
        );
    }

    match LlmMode::from_env(false) {
        Ok(mode) => println!(
            "[OK]   mode LLM par défaut : {} [source : {}]",
            mode.label(),
            mode.analysis_source().label()
        ),
        Err(_) => println!(
            "[INFO] aucun LLM configuré : utilise --mock, ou définis OPENAI_API_KEY, ou OMNIRADAR_LLM_CMD"
        ),
    }
    if std::env::var("OMNIRADAR_LLM_CMD")
        .map(|t| !t.trim().is_empty())
        .unwrap_or(false)
    {
        println!(
            "[OK]   OMNIRADAR_LLM_CMD défini (hook CLI/FreeBuff actif, source enregistrée : cli_wrapper)"
        );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_inbox_strips_utf8_bom() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("{\"error\":\"dépôt introuvable — échec\"}\n".as_bytes());
        let text = decode_text_bytes(&bytes);
        assert!(text.starts_with('{'));
        assert!(text.contains("dépôt introuvable — échec"));
    }

    #[test]
    fn decode_inbox_recovers_legacy_windows_1252_accents() {
        // "échec déjà" encodé en Windows-1252 (é = 0xE9, à = 0xE0).
        let bytes = b"\xE9chec d\xE9j\xE0";
        let text = decode_text_bytes(bytes);
        assert_eq!(text, "échec déjà");
    }

    #[test]
    fn decode_inbox_keeps_valid_utf8_without_bom() {
        let text = decode_text_bytes("échec d’analyse".as_bytes());
        assert_eq!(text, "échec d’analyse");
    }

    #[test]
    fn clean_error_message_is_single_line_and_bounded() {
        let raw = format!("ligne1\r\nligne2\t{}", "é".repeat(2000));
        let out = clean_error_message(&raw);
        assert!(!out.contains('\n'));
        assert!(!out.contains('\r'));
        assert!(out.chars().count() <= ERROR_CHAR_LIMIT + 6);
        assert!(out.ends_with("[...]"));
    }

    #[test]
    fn save_and_load_inbox_roundtrip_with_accents() {
        // Test isolé du répertoire courant : vérifie le roundtrip via les helpers de décodage.
        let item = InboxItem {
            url: "https://github.com/owner/repo".to_string(),
            owner: "owner".to_string(),
            repo: "repo".to_string(),
            added_at: now_iso(),
            status: QueueStatus::Failed,
            updated_at: Some(now_iso()),
            folder: None,
            error: Some(clean_error_message(
                "quota API atteint — réessaie plus tard",
            )),
            canonical_full_name: Some("owner/repo".to_string()),
        };
        let line = serde_json::to_string(&item).unwrap();
        let decoded = decode_text_bytes(line.as_bytes());
        let back: InboxItem = serde_json::from_str(&decoded).unwrap();
        assert_eq!(
            back.error.as_deref(),
            Some("quota API atteint — réessaie plus tard")
        );
        assert_eq!(back.status, QueueStatus::Failed);
        assert_eq!(back.dedup_key(), "owner/repo");
    }

    #[test]
    fn apply_canonical_name_updates_owner_repo_and_url() {
        let mut item = InboxItem {
            url: "https://github.com/old/name".to_string(),
            owner: "old".to_string(),
            repo: "name".to_string(),
            added_at: now_iso(),
            status: QueueStatus::Pending,
            updated_at: None,
            folder: None,
            error: None,
            canonical_full_name: None,
        };
        apply_canonical_name(&mut item, "NewOwner/NewRepo");
        assert_eq!(item.owner, "NewOwner");
        assert_eq!(item.repo, "NewRepo");
        assert_eq!(item.url, "https://github.com/NewOwner/NewRepo");
        assert_eq!(
            item.canonical_full_name.as_deref(),
            Some("NewOwner/NewRepo")
        );
    }
}
