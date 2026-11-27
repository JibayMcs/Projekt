//! Sortie vers l'écran (fenêtre de sortie, projecteur, rendu sans fenêtre).

use crate::{NodeKindDef, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("sortie.ecran", "Sortie écran", "Sortie").avec_entree("entree", PortType::Texture)
}

definir_noeud!(definition);
