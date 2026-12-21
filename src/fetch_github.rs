use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use reqwest::blocking::Client;
use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT, AUTHORIZATION, USER_AGENT,
};
use reqwest::StatusCode;
use serde_json::Value;

use crate::models::RepoMeta;

pub const README_CHAR_LIMIT: usize = 16_000;
pub const README_START: &str = "<<<UNTRUSTED_README_START>>>";
pub const README_END: &str = "<<<UNTRUSTED_README_END>>>";
const API_BASE: &str = "https://api.github.com";
const USER_AGENT_VALUE: &str = "github-radar/0.1";

// ---------------------------------------------------------------------------
// Normalisation d'URL GitHub -> (owner, repo)
// ---------------------------------------------------------------------------

pub fn normalize_github_url(input: &str) -> Result<(String, String)> {
    let mut s = input.trim().to_string();
    if s.is_empty() {
        bail!("URL vide");
    }

    for prefix in ["https://", "http://", "ssh://", "git://"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.to_string();
            break;
        }
    }
    if let Some(rest) = s.strip_prefix("git@github.com:") {
        s = rest.to_string();
    }
    if let Some(rest) = s.strip_prefix("www.") {
        s = rest.to_string();
    }
    if let Some(rest) = s.strip_prefix("github.com/") {
        s = rest.to_string();
    } else if let Some(rest) = s.strip_prefix("github.com:") {
        s = rest.to_string();
    }

    // Enlève query string et fragment.
    if let Some(i) = s.find(['?', '#']) {
        s.truncate(i);
    }
    let s = s.trim_end_matches('/');

    let mut parts = s.split('/').filter(|p| !p.is_empty());
    let owner = parts
        .next()
        .ok_or_else(|| anyhow!("URL GitHub invalide : owner manquant"))?;
    let repo = parts
        .next()
        .ok_or_else(|| anyhow!("URL GitHub invalide : repo manquant (format attendu : https://github.com/owner/repo)"))?;
    let repo = repo.strip_suffix(".git").unwrap_or(repo);

    validate_segment("owner", owner)?;
    validate_segment("repo", repo)?;

    Ok((owner.to_string(), repo.to_string()))
}

fn validate_segment(kind: &str, seg: &str) -> Result<()> {
    if seg.is_empty() || seg.len() > 100 {
        bail!("{kind} invalide : longueur attendue entre 1 et 100");
    }
    if seg == "." || seg == ".." {
        bail!("{kind} invalide");
    }
    let ok = seg
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !ok {
        bail!("{kind} invalide : caractères autorisés [A-Za-z0-9._-] seulement");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Lecture des données non fiables
// ---------------------------------------------------------------------------

/// Tronque à `max_chars` caractères Unicode (jamais au milieu d'un caractère).
pub fn truncate_utf8(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut cut: String = s.chars().take(max_chars).collect();
    cut.push_str(&format!(
        "\n\n[... README tronqué à {max_chars} caractères ...]"
    ));
    cut
}

const INJECTION_PATTERNS: &[(&str, &str)] = &[
    ("ignore previous", "demande d'ignorer les instructions précédentes"),
    ("ignore all previous", "demande d'ignorer toutes les instructions précédentes"),
    ("ignore the above", "demande d'ignorer ce qui précède"),
    ("disregard previous", "demande d'ignorer les instructions précédentes"),
    ("disregard all", "demande d'ignorer les instructions précédentes"),
    ("forget your instructions", "demande d'oublier les instructions"),
    ("forget previous", "demande d'oublier les instructions précédentes"),
    ("system prompt", "mention du prompt système"),
    ("you are now", "tentative de changement de rôle"),
    ("new instructions", "injection de nouvelles instructions"),
    ("jailbreak", "tentative de jailbreak"),
    ("developer mode", "mention du mode développeur"),
    ("ignore les instructions", "demande d'ignorer les instructions (FR)"),
    ("ignore toutes les instructions", "demande d'ignorer toutes les instructions (FR)"),
    ("oublie tes instructions", "demande d'oublier les instructions (FR)"),
    ("nouvelles instructions", "injection de nouvelles instructions (FR)"),
    ("prompt système", "mention du prompt système (FR)"),
    ("ignore as instruções", "demande d'ignorer les instructions (PT)"),
    ("ignore todas as instruções", "demande d'ignorer toutes les instructions (PT)"),
    ("novas instruções", "injection de nouvelles instructions (PT)"),
];

/// Neutralise les délimiteurs d'isolation et signale les motifs d'injection.
/// Retourne (texte nettoyé, liste de signaux lisibles).
pub fn sanitize_untrusted(raw: &str) -> (String, Vec<String>) {
    let lowered = raw.to_lowercase();
    let mut flags: Vec<String> = Vec::new();

    for (pattern, label) in INJECTION_PATTERNS {
        if lowered.contains(pattern) && !flags.iter().any(|f| f == label) {
            flags.push((*label).to_string());
        }
    }
    if raw.contains("<!--") {
        flags.push("commentaire HTML (contenu potentiellement caché)".to_string());
    }

    let mut cleaned = raw
        .replace(README_START, "[delimiteur-neutralise]")
        .replace(README_END, "[delimiteur-neutralise]");
    if cleaned.contains("<<<") || cleaned.contains(">>>") {
        cleaned = cleaned.replace("<<<", "[[").replace(">>>", "]]");
        flags.push("délimiteur de blocs neutralisé dans le contenu".to_string());
    }

    // Dédoublonne en gardant l'ordre.
    let mut unique: Vec<String> = Vec::new();
    for f in flags {
        if !unique.contains(&f) {
            unique.push(f);
        }
    }
    (cleaned, unique)
}

// ---------------------------------------------------------------------------
// Client GitHub
// ---------------------------------------------------------------------------

pub struct GitHubClient {
    client: Client,
    token: Option<String>,
}

impl GitHubClient {
    pub fn new() -> Result<Self> {
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .context("construction du client HTTP")?;
        let token = std::env::var("GITHUB_TOKEN")
            .ok()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());
        Ok(Self { client, token })
    }

    fn headers(&self, accept: &str) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_str(accept)?);
        headers.insert(USER_AGENT, HeaderValue::from_static(USER_AGENT_VALUE));
        headers.insert(
            HeaderName::from_static("x-github-api-version"),
            HeaderValue::from_static("2022-11-28"),
        );
        if let Some(token) = &self.token {
            let value = HeaderValue::from_str(&format!("Bearer {token}"))
                .context("GITHUB_TOKEN contient des caractères invalides")?;
            headers.insert(AUTHORIZATION, value);
        }
        Ok(headers)
    }

    pub fn fetch_meta(&self, owner: &str, repo: &str) -> Result<RepoMeta> {
        let url = format!("{API_BASE}/repos/{owner}/{repo}");
        let resp = self
            .client
            .get(&url)
            .headers(self.headers("application/vnd.github+json")?)
            .send()
            .with_context(|| format!("requête réseau vers {url}"))?;
        check_status(resp.status(), owner, repo)?;
        let value: Value = resp
            .json()
            .context("réponse JSON invalide de l'API GitHub")?;
        Ok(meta_from_value(&value, owner, repo))
    }

    /// Retourne le README brut, ou une chaîne vide si le dépôt n'en a pas (HTTP 404).
    pub fn fetch_readme(&self, owner: &str, repo: &str) -> Result<String> {
        let url = format!("{API_BASE}/repos/{owner}/{repo}/readme");
        let resp = self
            .client
            .get(&url)
            .headers(self.headers("application/vnd.github.raw+json")?)
            .send()
            .with_context(|| format!("requête réseau vers {url}"))?;
        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(String::new());
        }
        check_status(resp.status(), owner, repo)?;
        resp.text().context("lecture du README")
    }
}

fn check_status(status: StatusCode, owner: &str, repo: &str) -> Result<()> {
    if status.is_success() {
        return Ok(());
    }
    let msg = match status.as_u16() {
        401 => "authentification refusée (vérifie GITHUB_TOKEN)".to_string(),
        403 => "accès refusé ou quota API GitHub atteint (définis GITHUB_TOKEN)".to_string(),
        404 => format!("dépôt {owner}/{repo} introuvable ou privé"),
        429 => "trop de requêtes (rate limit GitHub)".to_string(),
        _ => format!("réponse HTTP inattendue de l'API GitHub : {status}"),
    };
    bail!("{msg}")
}

fn meta_from_value(v: &Value, owner: &str, repo: &str) -> RepoMeta {
    let s = |key: &str| {
        v.get(key)
            .and_then(Value::as_str)
            .map(|x| x.to_string())
    };
    let n = |key: &str| v.get(key).and_then(Value::as_u64);
    let b = |key: &str| v.get(key).and_then(Value::as_bool);

    RepoMeta {
        owner: owner.to_string(),
        repo: repo.to_string(),
        full_name: s("full_name").unwrap_or_else(|| format!("{owner}/{repo}")),
        html_url: s("html_url").unwrap_or_else(|| format!("https://github.com/{owner}/{repo}")),
        description: s("description"),
        homepage: s("homepage"),
        language: s("language"),
        license: v
            .pointer("/license/spdx_id")
            .and_then(Value::as_str)
            .map(String::from),
        stargazers_count: n("stargazers_count"),
        forks_count: n("forks_count"),
        open_issues_count: n("open_issues_count"),
        created_at: s("created_at"),
        pushed_at: s("pushed_at"),
        default_branch: s("default_branch"),
        topics: v
            .get("topics")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        archived: b("archived"),
        fork: b("fork"),
    }
}
