//! Application Projekt v3 : éditeur de nœuds egui, aperçus wgpu et fenêtre de sortie.
//!
//! La logique sans fenêtre (synchronisation éditeur vers commandes, projet, code) est
//! testable seule ; [`app`] contient l'interface eframe.

pub mod aide;
pub mod apercus;
pub mod app;
pub mod bibliotheque;
pub mod cadence;
pub mod catalogue;
pub mod cli;
pub mod code;
pub mod commentaires;
pub mod courbes;
pub mod deposer;
pub mod diagnostic_audio;
pub mod ecrans;
pub mod essai;
pub mod gpu;
pub mod liaison;
pub mod master;
pub mod mcp;
pub mod mise_a_jour;
pub mod mise_en_page;
pub mod modes_apercu;
pub mod performance;
pub mod presse_papiers;
pub mod projet;
pub mod recherche;
pub mod sync;
pub mod theme;
pub mod toasts;
pub mod vue;

/// Version de Projekt, lue depuis le workspace.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_version_est_renseignee() {
        assert!(!super::version().is_empty());
    }
}
