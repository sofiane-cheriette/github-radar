use clap::{Parser, Subcommand};

/// GitHub Radar — capture, analyse et fiche Markdown/PDF de dépôts GitHub.
#[derive(Debug, Parser)]
#[command(name = "radar", version, about = "GitHub Radar V1")]
pub struct Cli {
    /// Utilise l'analyse factice déterministe (hors ligne, sans clé API)
    #[arg(long, global = true)]
    pub mock: bool,

    #[command(subcommand)]
    pub command: Commands,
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
