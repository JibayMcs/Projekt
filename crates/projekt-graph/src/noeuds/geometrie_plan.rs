//! Plan horizontal (XZ) subdivisé.

use super::geometrie_commun::{avec_apercu, entier, flottant, nouveau};
use crate::{NodeKindDef, definir_noeud};

fn definition() -> NodeKindDef {
    avec_apercu(
        nouveau("geometrie.plan", "Plan")
            .avec_parametre(flottant("largeur", "Largeur (X)", 2.0, 0.001, 1000.0))
            .avec_parametre(flottant("profondeur", "Profondeur (Z)", 2.0, 0.001, 1000.0))
            .avec_parametre(entier("divisions_x", "Divisions en X (1 à 1024)", 8, 1, 1024))
            .avec_parametre(entier("divisions_z", "Divisions en Z (1 à 1024)", 8, 1, 1024)),
    )
}

definir_noeud!(definition);
