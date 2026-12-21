//! Squelette V3 : croisement de l'analyse avec les projets existants.
//! V1 = mode dry-run uniquement : affiche un résumé, ne lit aucun projet, ne modifie rien.

use anyhow::Result;

use crate::models::{Analysis, CategoriesConfig};

/// Affiche ce que ferait le matching V3. Aucune source de projets n'est configurée en V1.
pub fn dry_run(analysis: &Analysis, cfg: &CategoriesConfig) -> Result<()> {
    println!("  [match_projects] dry-run (V3 à venir)");
    println!("    repo   : {}", analysis.repo_name);
    println!(
        "    dossier: {} (catégorie connue: {})",
        analysis.folder,
        cfg.contains(&analysis.folder)
    );
    println!("    tags   : {}", analysis.tags.join(", "));
    println!("    projets existants : Non précisé (aucune source configurée en V1)");
    Ok(())
}
