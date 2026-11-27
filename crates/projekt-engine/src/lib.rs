//! Évaluation du graphe et rendu wgpu de Projekt.

/// Nom du moteur de rendu.
pub const ENGINE_NAME: &str = "projekt-engine";

#[cfg(test)]
mod tests {
    #[test]
    fn le_nom_du_moteur_est_renseigne() {
        assert!(!super::ENGINE_NAME.is_empty());
    }
}
