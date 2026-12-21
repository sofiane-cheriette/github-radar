use clap::{Parser, Subcommand, ValueEnum};

/// GitHub Radar — capture, analyse et fiche Markdown/PDF de dépôts GitHub.
#[derive(Debug, Parser)]
#[command(name = "radar", version, about = "GitHub Radar V2")]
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

    /// Exporte les fiches Markdown en PDF via l'outil externe configuré
    Export {
        /// Exporte toutes les fiches sous data/repos
        #[arg(long)]
        all: bool,
    },

    /// Vérifie la configuration et les dépendances locales
    Doctor,
}
