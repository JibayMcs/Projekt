//! Modèle du graphe de nœuds de Projekt (Texture, Canaux, Géométrie, Valeur), sans GPU.

/// Version du modèle de graphe.
pub const MODEL_VERSION: u32 = 1;

#[cfg(test)]
mod tests {
    #[test]
    fn version_du_modele_est_positive() {
        assert!(super::MODEL_VERSION >= 1);
    }
}
