use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

/// GitHub Radar — capture, analyse et fiche Markdown/PDF de dépôts GitHub.
#[derive(Debug, Parser)]
#[command(name = "radar", version, about = "GitHub Radar V3")]
pub struct Cli {
    /// Utilise l'analyse factice déterministe (hors ligne, sans clé API)
    #[arg(long, global = true)]
    pub mock: bool,

    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum RetryStatus {
    /// Entrées en échec (erreur réseau, HTTP)
    Failed,
    /// Entrées en quarantaine (JSON invalide après 2 tentatives)
    Quarantined,
    /// Entrées en échec et en quarantaine
    All,
}

impl RetryStatus {
    pub fn label(&self) -> &'static str {
        match self {
            RetryStatus::Failed => "failed",
            RetryStatus::Quarantined => "quarantined",
            RetryStatus::All => "all",
        }
    }
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Ajoute une URL GitHub à la file d'attente (data/inbox.jsonl)
    Add { url: String },

    /// Traite jusqu'à <limit> entrées en attente
    Run {
        /// Nombre maximum d'entrées à traiter
        #[arg(long, default_value_t = 3)]
        limit: usize,

        /// Force le dossier de sortie (doit exister dans config/categories.json)
        #[arg(long)]
        folder: Option<String>,
    },

    /// Remet en attente des entrées en échec ou en quarantaine
    Retry {
        /// Statut des entrées à remettre en attente
        #[arg(long, value_enum)]
        status: RetryStatus,
    },

    /// Analyse un README isolé (README-only, sans toucher à inbox.jsonl)
    SuggestReadme {
        /// Chemin du fichier README à analyser
        readme: PathBuf,

        /// Nombre maximum de projets locaux proposés
        #[arg(long, default_value_t = 3)]
        top: usize,
    },

    /// Exporte les fiches Markdown en PDF via l'outil externe configuré
    Export {
        /// Exporte toutes les fiches sous data/repos
        #[arg(long)]
        all: bool,
    },

    /// Vérifie la configuration et les dépendances locales
    Doctor,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggest_readme_parses_with_default_and_custom_top() {
        let cli = Cli::try_parse_from(["radar", "suggest-readme", "README.md"])
            .expect("sous-commande valide");
        match cli.command {
            Commands::SuggestReadme { readme, top } => {
                assert_eq!(readme, PathBuf::from("README.md"));
                assert_eq!(top, 3);
            }
            other => panic!("commande inattendue : {other:?}"),
        }
        let cli = Cli::try_parse_from(["radar", "suggest-readme", "doc.md", "--top", "5"])
            .expect("option --top valide");
        match cli.command {
            Commands::SuggestReadme { top, .. } => assert_eq!(top, 5),
            other => panic!("commande inattendue : {other:?}"),
        }
    }
}
