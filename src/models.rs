use std::fs;
use std::path::Path;

use anyhow::{bail, Context, Result};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};

pub const NOT_SPECIFIED: &str = "Non précisé";

pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn not_specified_or(opt: &Option<String>) -> String {
    match opt {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => NOT_SPECIFIED.to_string(),
    }
}

pub fn opt_u64(opt: Option<u64>) -> String {
    match opt {
        Some(v) => v.to_string(),
        None => NOT_SPECIFIED.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Catégories autorisées
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub keywords: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoriesConfig {
    #[serde(default = "default_misc")]
    pub default_folder: String,
    pub categories: Vec<Category>,
}

fn default_misc() -> String {
    "misc".to_string()
}

impl CategoriesConfig {
    pub fn load(path: &Path) -> Result<Self> {
        let raw =
            fs::read_to_string(path).with_context(|| format!("lecture {}", path.display()))?;
        let cfg: CategoriesConfig =
            serde_json::from_str(&raw).with_context(|| format!("parse JSON {}", path.display()))?;
        if cfg.categories.is_empty() {
            bail!("{} ne contient aucune catégorie", path.display());
        }
        for cat in &cfg.categories {
            let id = cat.id.trim();
            if id.is_empty()
                || !id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                bail!(
                    "identifiant de catégorie invalide '{}' dans {}",
                    cat.id,
                    path.display()
                );
            }
        }
        if !cfg.contains(&cfg.default_folder) {
            bail!(
                "default_folder '{}' absent de {}",
                cfg.default_folder,
                path.display()
            );
        }
        Ok(cfg)
    }

    pub fn contains(&self, id: &str) -> bool {
        self.categories.iter().any(|c| c.id == id)
    }

    /// Dossier de repli : "misc" s'il existe, sinon default_folder, sinon la première catégorie.
    pub fn fallback_folder(&self) -> String {
        if self.contains("misc") {
            "misc".to_string()
        } else if self.contains(&self.default_folder) {
            self.default_folder.clone()
        } else {
            self.categories[0].id.clone()
        }
    }

    pub fn prompt_list(&self) -> String {
        let mut out = String::new();
        for cat in &self.categories {
            let kw = if cat.keywords.is_empty() {
                "aucun mot-clé".to_string()
            } else {
                cat.keywords.join(", ")
            };
            out.push_str(&format!(
                "- {} : {} (mots-clés : {})\n",
                cat.id, cat.label, kw
            ));
        }
        out.push_str(&format!(
            "Repli obligatoire si aucune catégorie ne convient : {}\n",
            self.fallback_folder()
        ));
        out
    }
}

// ---------------------------------------------------------------------------
// File d'attente
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueStatus {
    Pending,
    Done,
    Quarantined,
    Failed,
}

impl QueueStatus {
    pub fn label(&self) -> &'static str {
        match self {
            QueueStatus::Pending => "en attente",
            QueueStatus::Done => "analysé",
            QueueStatus::Quarantined => "en quarantaine",
            QueueStatus::Failed => "en échec",
        }
    }
}

fn default_status() -> QueueStatus {
    QueueStatus::Pending
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxItem {
    pub url: String,
    pub owner: String,
    pub repo: String,
    pub added_at: String,
    #[serde(default = "default_status")]
    pub status: QueueStatus,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    /// Nom canonique `owner/repo` renvoyé par l'API GitHub (après redirection/renommage).
    #[serde(default)]
    pub canonical_full_name: Option<String>,
}

impl InboxItem {
    /// Clé de dédoublonnage : `full_name` canonique s'il est connu, sinon `owner/repo`.
    pub fn dedup_key(&self) -> String {
        match &self.canonical_full_name {
            Some(full) if !full.trim().is_empty() => full.trim().to_lowercase(),
            _ => format!("{}/{}", self.owner, self.repo).to_lowercase(),
        }
    }
}

// ---------------------------------------------------------------------------
// Métadonnées GitHub
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RepoMeta {
    pub owner: String,
    pub repo: String,
    pub full_name: String,
    pub html_url: String,
    pub description: Option<String>,
    pub homepage: Option<String>,
    pub language: Option<String>,
    pub license: Option<String>,
    pub stargazers_count: Option<u64>,
    pub forks_count: Option<u64>,
    pub open_issues_count: Option<u64>,
    pub created_at: Option<String>,
    pub pushed_at: Option<String>,
    pub default_branch: Option<String>,
    #[serde(default)]
    pub topics: Vec<String>,
    pub archived: Option<bool>,
    pub fork: Option<bool>,
}

// ---------------------------------------------------------------------------
// Analyse structurée
// ---------------------------------------------------------------------------

/// Origine réelle de l'analyse, posée par github-radar (jamais par le modèle).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisSource {
    /// Analyse factice déterministe (`--mock`).
    Mock,
    /// Réponse d'une commande externe (`OMNIRADAR_LLM_CMD`, wrapper ou script de test).
    CliWrapper,
    /// Réponse d'une API compatible OpenAI.
    LlmApi,
}

impl Default for AnalysisSource {
    /// Fichiers V1 sans champ `analysis_source` : traités comme issus d'une API.
    fn default() -> Self {
        AnalysisSource::LlmApi
    }
}

impl AnalysisSource {
    pub fn label(&self) -> &'static str {
        match self {
            AnalysisSource::Mock => "mock",
            AnalysisSource::CliWrapper => "cli_wrapper",
            AnalysisSource::LlmApi => "llm_api",
        }
    }
}

/// Projet local rapproché d'une analyse. Calculé localement, jamais envoyé au LLM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMatch {
    pub name: String,
    pub score: u32,
    #[serde(default)]
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Analysis {
    pub repo_name: String,
    pub folder: String,
    pub tags: Vec<String>,
    pub summary: String,
    #[serde(default)]
    pub what_it_does: Vec<String>,
    #[serde(default)]
    pub use_cases: Vec<String>,
    #[serde(default)]
    pub limits_and_risks: Vec<String>,
    #[serde(default)]
    pub integration_ideas: Vec<String>,
    pub confidence_score: i64,
    pub integration_cost: String,
    #[serde(default)]
    pub missing_info: Vec<String>,
    #[serde(default)]
    pub security_flags: Vec<String>,
    /// Renseigné par le pipeline après validation (`mock`, `cli_wrapper`, `llm_api`).
    #[serde(default)]
    pub analysis_source: AnalysisSource,
    /// Top N des projets locaux proches, calculé par `match_projects` (jamais envoyé au LLM).
    #[serde(default)]
    pub project_matches: Vec<ProjectMatch>,
}

/// Valide l'analyse et normalise le dossier cible.
/// - Champs requis manquants, score hors 0..=100, coût invalide => Err (déclenche un retry).
/// - Dossier inconnu => repli sur "misc" (ou le dossier de repli configuré), avec trace dans missing_info.
/// - Tags et listes : nettoyés (espaces, doublons, chaînes vides retirées).
pub fn validate_and_normalize(mut a: Analysis, cfg: &CategoriesConfig) -> Result<Analysis, String> {
    let mut errs: Vec<String> = Vec::new();

    a.repo_name = a.repo_name.trim().to_string();
    if a.repo_name.is_empty() {
        errs.push("repo_name vide".to_string());
    }
    a.summary = a.summary.trim().to_string();
    if a.summary.is_empty() {
        errs.push("summary vide".to_string());
    }

    a.tags = clean_list(&a.tags)
        .into_iter()
        .map(|t| t.to_lowercase())
        .collect();
    a.tags.dedup();
    if a.tags.is_empty() {
        errs.push("tags vide (au moins 1 tag requis)".to_string());
    }
    if a.tags.len() > 8 {
        a.tags.truncate(8);
    }

    if !(0..=100).contains(&a.confidence_score) {
        errs.push(format!(
            "confidence_score hors bornes 0..=100 : {}",
            a.confidence_score
        ));
    }

    match normalize_cost(&a.integration_cost) {
        Some(cost) => a.integration_cost = cost,
        None => errs.push(format!(
            "integration_cost invalide '{}' (attendu : faible, moyen ou eleve)",
            a.integration_cost
        )),
    }

    a.what_it_does = clean_list(&a.what_it_does);
    a.use_cases = clean_list(&a.use_cases);
    a.limits_and_risks = clean_list(&a.limits_and_risks);
    a.integration_ideas = clean_list(&a.integration_ideas);
    a.missing_info = clean_list(&a.missing_info);
    a.security_flags = clean_list(&a.security_flags);

    if !errs.is_empty() {
        return Err(errs.join(" ; "));
    }

    let candidate = a.folder.trim().to_lowercase();
    if cfg.contains(&candidate) {
        a.folder = candidate;
    } else {
        let fallback = cfg.fallback_folder();
        a.missing_info.push(format!(
            "folder '{}' absent de categories.json : repli sur '{}'",
            a.folder, fallback
        ));
        a.folder = fallback;
    }

    Ok(a)
}

fn normalize_cost(raw: &str) -> Option<String> {
    match raw.trim().to_lowercase().as_str() {
        "faible" | "low" => Some("faible".to_string()),
        "moyen" | "moyenne" | "medium" => Some("moyen".to_string()),
        "eleve" | "élevé" | "élevée" | "high" => Some("eleve".to_string()),
        _ => None,
    }
}

fn clean_list(items: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let t = item.trim();
        if t.is_empty() {
            continue;
        }
        if !out.iter().any(|x| x.eq_ignore_ascii_case(t)) {
            out.push(t.to_string());
        }
    }
    out
}

impl Analysis {
    /// Fiche Markdown : source de vérité, exportable en PDF.
    pub fn render_markdown(&self, meta: &RepoMeta) -> String {
        let mut md = String::new();

        md.push_str(&format!("# {}\n\n", self.repo_name));
        md.push_str(&format!(
            "> Fiche générée par **github-radar** le {}. Source : <{}>\n\n",
            now_iso(),
            meta.html_url
        ));
        md.push_str(&format!(
            "**Dossier :** `{}` · **Confiance :** {}/100 · **Coût d'intégration :** {} · **Source :** `{}`\n\n",
            self.folder,
            self.confidence_score,
            self.integration_cost,
            self.analysis_source.label()
        ));
        md.push_str("**Tags :** ");
        let tags: Vec<String> = self.tags.iter().map(|t| format!("`{t}`")).collect();
        md.push_str(&tags.join(", "));
        md.push_str("\n\n");

        md.push_str("## En bref\n\n");
        md.push_str(self.summary.trim());
        md.push_str("\n\n");

        md.push_str("## Ce que ça fait\n\n");
        push_bullets(&mut md, &self.what_it_does);

        md.push_str("## Cas d'usage\n\n");
        push_bullets(&mut md, &self.use_cases);

        md.push_str("## Limites & risques\n\n");
        push_bullets(&mut md, &self.limits_and_risks);

        if !self.security_flags.is_empty() {
            md.push_str("### Signaux de sécurité (contenu non fiable)\n\n");
            push_bullets(&mut md, &self.security_flags);
        }

        md.push_str("## Pistes d'intégration dans un projet existant\n\n");
        push_bullets(&mut md, &self.integration_ideas);
        md.push_str(&format!(
            "**Score de confiance :** {}/100 — **Coût d'intégration :** {}\n\n",
            self.confidence_score, self.integration_cost
        ));

        md.push_str("## Correspondances avec les projets locaux\n\n");
        if self.project_matches.is_empty() {
            md.push_str(
                "- Aucune correspondance (manifeste `config/projects.local.json` absent ou aucun projet ne marque de points)\n\n",
            );
        } else {
            for m in &self.project_matches {
                md.push_str(&format!("### {} — score {}/100\n\n", m.name, m.score));
                push_bullets(&mut md, &m.reasons);
            }
        }

        md.push_str("## Métadonnées du dépôt\n\n");
        md.push_str("| Champ | Valeur |\n|---|---|\n");
        let rows: Vec<(&str, String)> = vec![
            ("Nom complet", meta.full_name.clone()),
            ("URL", meta.html_url.clone()),
            ("Description", not_specified_or(&meta.description)),
            ("Langage", not_specified_or(&meta.language)),
            ("Licence", not_specified_or(&meta.license)),
            ("Étoiles", opt_u64(meta.stargazers_count)),
            ("Forks", opt_u64(meta.forks_count)),
            ("Issues ouvertes", opt_u64(meta.open_issues_count)),
            ("Créé le", not_specified_or(&meta.created_at)),
            ("Dernier push", not_specified_or(&meta.pushed_at)),
            ("Branche par défaut", not_specified_or(&meta.default_branch)),
            ("Site", not_specified_or(&meta.homepage)),
            (
                "Topics",
                if meta.topics.is_empty() {
                    NOT_SPECIFIED.to_string()
                } else {
                    meta.topics.join(", ")
                },
            ),
            (
                "Archivé",
                match meta.archived {
                    Some(true) => "oui".to_string(),
                    Some(false) => "non".to_string(),
                    None => NOT_SPECIFIED.to_string(),
                },
            ),
            (
                "Fork",
                match meta.fork {
                    Some(true) => "oui".to_string(),
                    Some(false) => "non".to_string(),
                    None => NOT_SPECIFIED.to_string(),
                },
            ),
        ];
        for (key, value) in rows {
            md.push_str(&format!("| {key} | {} |\n", escape_table_cell(&value)));
        }
        md.push('\n');

        md.push_str("## Informations manquantes\n\n");
        if self.missing_info.is_empty() {
            md.push_str("- Aucune\n\n");
        } else {
            push_bullets(&mut md, &self.missing_info);
        }

        md
    }
}

fn push_bullets(md: &mut String, items: &[String]) {
    if items.is_empty() {
        md.push_str(&format!("- {NOT_SPECIFIED}\n\n"));
        return;
    }
    for item in items {
        let t = item.trim();
        if !t.is_empty() {
            md.push_str(&format!("- {t}\n"));
        }
    }
    md.push('\n');
}

fn escape_table_cell(value: &str) -> String {
    value.replace('|', "\\|").replace(['\r', '\n'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> CategoriesConfig {
        CategoriesConfig {
            default_folder: "misc".to_string(),
            categories: vec![
                Category {
                    id: "ai-tools".to_string(),
                    label: "Outils IA".to_string(),
                    keywords: vec!["llm".to_string()],
                },
                Category {
                    id: "cli-tools".to_string(),
                    label: "Outils CLI".to_string(),
                    keywords: vec!["cli".to_string()],
                },
                Category {
                    id: "misc".to_string(),
                    label: "Divers".to_string(),
                    keywords: Vec::new(),
                },
            ],
        }
    }

    fn valid_analysis() -> Analysis {
        Analysis {
            repo_name: "owner/repo".to_string(),
            folder: "ai-tools".to_string(),
            tags: vec!["llm".to_string()],
            summary: "Résumé valide.".to_string(),
            what_it_does: vec!["Fait une chose.".to_string()],
            use_cases: vec!["Cas d'usage.".to_string()],
            limits_and_risks: vec!["Limite.".to_string()],
            integration_ideas: vec!["Idée.".to_string()],
            confidence_score: 70,
            integration_cost: "faible".to_string(),
            missing_info: Vec::new(),
            security_flags: Vec::new(),
            analysis_source: AnalysisSource::Mock,
            project_matches: Vec::new(),
        }
    }

    #[test]
    fn confidence_score_bounds_are_inclusive() {
        let cfg = cfg();
        for score in [0, 1, 50, 99, 100] {
            let mut a = valid_analysis();
            a.confidence_score = score;
            let out = validate_and_normalize(a, &cfg).expect("score dans 0..=100 accepté");
            assert_eq!(out.confidence_score, score);
        }
    }

    #[test]
    fn confidence_score_out_of_range_is_rejected() {
        let cfg = cfg();
        for score in [-1, -100, 101, 1000] {
            let mut a = valid_analysis();
            a.confidence_score = score;
            let err = validate_and_normalize(a, &cfg).expect_err("score hors bornes refusé");
            assert!(
                err.contains("confidence_score"),
                "message inattendu : {err}"
            );
        }
    }

    #[test]
    fn integration_cost_is_normalized() {
        assert_eq!(normalize_cost("faible").as_deref(), Some("faible"));
        assert_eq!(normalize_cost(" Low ").as_deref(), Some("faible"));
        assert_eq!(normalize_cost("moyen").as_deref(), Some("moyen"));
        assert_eq!(normalize_cost("Moyenne").as_deref(), Some("moyen"));
        assert_eq!(normalize_cost("MEDIUM").as_deref(), Some("moyen"));
        assert_eq!(normalize_cost("élevé").as_deref(), Some("eleve"));
        assert_eq!(normalize_cost("Élevée").as_deref(), Some("eleve"));
        assert_eq!(normalize_cost("high").as_deref(), Some("eleve"));
        assert_eq!(normalize_cost("eleve").as_deref(), Some("eleve"));
        assert_eq!(normalize_cost("gratuit"), None);
        assert_eq!(normalize_cost(""), None);
    }

    #[test]
    fn invalid_integration_cost_triggers_retry() {
        let cfg = cfg();
        let mut a = valid_analysis();
        a.integration_cost = "gratuit".to_string();
        let err = validate_and_normalize(a, &cfg).expect_err("coût invalide refusé");
        assert!(
            err.contains("integration_cost"),
            "message inattendu : {err}"
        );
    }

    #[test]
    fn integration_cost_accepted_and_normalized() {
        let cfg = cfg();
        let mut a = valid_analysis();
        a.integration_cost = "ÉLEVÉ".to_string();
        let out = validate_and_normalize(a, &cfg).expect("coût valide accepté");
        assert_eq!(out.integration_cost, "eleve");
    }

    #[test]
    fn unknown_folder_falls_back_to_misc_with_trace() {
        let cfg = cfg();
        let mut a = valid_analysis();
        a.folder = "inconnu".to_string();
        let out = validate_and_normalize(a, &cfg).expect("repli accepté");
        assert_eq!(out.folder, "misc");
        assert!(out
            .missing_info
            .iter()
            .any(|m| m.contains("inconnu") && m.contains("misc")));
    }

    #[test]
    fn folder_is_lowercased_and_trimmed() {
        let cfg = cfg();
        let mut a = valid_analysis();
        a.folder = "  CLI-Tools ".to_string();
        let out = validate_and_normalize(a, &cfg).expect("catégorie connue acceptée");
        assert_eq!(out.folder, "cli-tools");
        assert!(out.missing_info.is_empty());
    }

    #[test]
    fn tags_are_cleaned_lowercased_deduplicated_and_capped() {
        let cfg = cfg();
        let mut a = valid_analysis();
        a.tags = vec![
            " Rust ".to_string(),
            "rust".to_string(),
            "".to_string(),
            "cli".to_string(),
            "a".to_string(),
            "b".to_string(),
            "c".to_string(),
            "d".to_string(),
            "e".to_string(),
            "f".to_string(),
            "g".to_string(),
        ];
        let out = validate_and_normalize(a, &cfg).expect("tags valides");
        assert_eq!(out.tags.len(), 8);
        assert_eq!(out.tags[0], "rust");
        assert_eq!(out.tags[1], "cli");
    }

    #[test]
    fn empty_required_fields_are_rejected() {
        let cfg = cfg();
        let mut a = valid_analysis();
        a.repo_name = "   ".to_string();
        a.summary = "".to_string();
        a.tags = vec!["  ".to_string()];
        let err = validate_and_normalize(a, &cfg).expect_err("champs requis vides refusés");
        assert!(err.contains("repo_name"));
        assert!(err.contains("summary"));
        assert!(err.contains("tags"));
    }

    #[test]
    fn analysis_source_serializes_as_snake_case() {
        assert_eq!(
            serde_json::to_string(&AnalysisSource::Mock).unwrap(),
            "\"mock\""
        );
        assert_eq!(
            serde_json::to_string(&AnalysisSource::CliWrapper).unwrap(),
            "\"cli_wrapper\""
        );
        assert_eq!(
            serde_json::to_string(&AnalysisSource::LlmApi).unwrap(),
            "\"llm_api\""
        );
    }

    #[test]
    fn analysis_source_defaults_to_llm_api_for_v1_files() {
        let raw = r#"{
            "repo_name": "o/r", "folder": "misc", "tags": ["x"], "summary": "s",
            "confidence_score": 40, "integration_cost": "faible"
        }"#;
        let a: Analysis = serde_json::from_str(raw).expect("JSON V1 lisible");
        assert_eq!(a.analysis_source, AnalysisSource::LlmApi);
    }

    #[test]
    fn render_markdown_includes_project_matches() {
        let cfg = cfg();
        let mut a = validate_and_normalize(valid_analysis(), &cfg).unwrap();
        a.project_matches = vec![ProjectMatch {
            name: "exemple-veille".to_string(),
            score: 65,
            reasons: vec!["dossier 'ai-tools' couvert par le projet (+25)".to_string()],
        }];
        let meta: RepoMeta = serde_json::from_value(serde_json::json!({
            "owner": "o",
            "repo": "r",
            "full_name": "o/r",
            "html_url": "https://github.com/o/r",
            "description": null,
            "homepage": null,
            "language": null,
            "license": null,
            "stargazers_count": null,
            "forks_count": null,
            "open_issues_count": null,
            "created_at": null,
            "pushed_at": null,
            "default_branch": null,
            "archived": null,
            "fork": null
        }))
        .unwrap();
        let md = a.render_markdown(&meta);
        assert!(md.contains("## Correspondances avec les projets locaux"));
        assert!(md.contains("### exemple-veille — score 65/100"));
        assert!(md.contains("dossier 'ai-tools' couvert par le projet (+25)"));

        a.project_matches.clear();
        let empty = a.render_markdown(&meta);
        assert!(empty.contains("Aucune correspondance"));
    }

    #[test]
    fn inbox_dedup_key_prefers_canonical_full_name() {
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
        assert_eq!(item.dedup_key(), "old/name");
        item.canonical_full_name = Some("NewOwner/NewName".to_string());
        assert_eq!(item.dedup_key(), "newowner/newname");
    }
}
