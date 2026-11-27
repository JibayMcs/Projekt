//! Sortie vers l'écran (fenêtre de sortie, projecteur, rendu sans fenêtre).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

/// Paramètre `ecran` : écran de la fenêtre de sortie en plein écran (0 : celui où se trouve
/// la fenêtre ; n : le n-ième écran détecté). Chaque nœud de sortie a sa propre fenêtre.
pub const PARAM_ECRAN: &str = "ecran";

fn definition() -> NodeKindDef {
    NodeKindDef::new("sortie.ecran", "Sortie écran", "Sortie")
        .avec_entree("entree", PortType::Texture)
        .avec_parametre(ParamDef::new(PARAM_ECRAN, "Écran", ParamValue::Int(0)).plage(0.0, 32.0))
}

definir_noeud!(definition);
