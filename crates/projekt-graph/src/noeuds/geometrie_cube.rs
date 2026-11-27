//! Cube (ou pavé) dont les faces peuvent être subdivisées.

use super::geometrie_commun::{avec_apercu, entier, flottant, nouveau};
use crate::{NodeKindDef, definir_noeud};

fn definition() -> NodeKindDef {
    avec_apercu(
        nouveau("geometrie.cube", "Cube")
            .avec_parametre(flottant("taille_x", "Taille X", 1.0, 0.001, 1000.0))
            .avec_parametre(flottant("taille_y", "Taille Y", 1.0, 0.001, 1000.0))
            .avec_parametre(flottant("taille_z", "Taille Z", 1.0, 0.001, 1000.0))
            .avec_parametre(entier("divisions", "Divisions par face (1 à 256)", 1, 1, 256)),
    )
}

definir_noeud!(definition);
