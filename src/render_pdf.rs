use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

pub const DEFAULT_PDF_CMD: &str = "pandoc {input} -o {output}";

/// Modèle de commande externe d'export PDF.
/// Configurable par la variable d'environnement RADAR_PDF_CMD.
/// Placeholders : {input} (chemin du fiche.md) et {output} (chemin du fiche.pdf).
pub fn pdf_command_template() -> String {
    std::env::var("RADAR_PDF_CMD")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_PDF_CMD.to_string())
}

/// Vérifie si le programme externe semble disponible (test `--version`).
/// Retourne (modèle de commande, disponible).
pub fn program_available() -> (String, bool) {
    let template = pdf_command_template();
    let program = template.split_whitespace().next().unwrap_or("").to_string();
    if program.is_empty() {
        return (template, false);
    }
    let available = Command::new(&program)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    (template, available)
}

/// Exporte un fiche.md en fiche.pdf à côté du Markdown.
/// Ne panique jamais : retourne Err(String) en cas d'échec.
pub fn export_pdf(markdown: &Path) -> Result<PathBuf, String> {
    if !markdown.is_file() {
        return Err(format!(
            "fichier Markdown introuvable : {}",
            markdown.display()
        ));
    }
    let output = markdown.with_extension("pdf");
    let template = pdf_command_template();
    let input_q = quote_arg(&markdown.display().to_string());
    let output_q = quote_arg(&output.display().to_string());
    let command = template
        .replace("{input}", &input_q)
        .replace("{output}", &output_q);

    let status =
        run_shell(&command).map_err(|e| format!("impossible de lancer l'outil PDF : {e}"))?;
    if !status.success() {
        let _ = std::fs::remove_file(&output);
        let code = status
            .code()
            .map(|c| c.to_string())
            .unwrap_or_else(|| "signal".to_string());
        return Err(format!(
            "l'outil PDF a échoué (code {code}). Commande : {command}"
        ));
    }
    if !output.is_file() {
        return Err(format!(
            "commande exécutée mais {} est introuvable. Commande : {command}",
            output.display()
        ));
    }
    Ok(output)
}

fn quote_arg(arg: &str) -> String {
    format!("\"{}\"", arg.replace('"', "\\\""))
}

#[cfg(windows)]
fn run_shell(command: &str) -> std::io::Result<ExitStatus> {
    use std::os::windows::process::CommandExt;
    // raw_arg : évite le double quoting de Rust qui casse les chemins entre guillemets sous cmd /C.
    Command::new("cmd").arg("/C").raw_arg(command).status()
}

#[cfg(not(windows))]
fn run_shell(command: &str) -> std::io::Result<ExitStatus> {
    Command::new("sh").args(["-c", command]).status()
}
