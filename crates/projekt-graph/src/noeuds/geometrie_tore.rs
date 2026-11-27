//! Tore d'axe vertical.

use super::geometrie_commun::{avec_apercu, entier, flottant, nouveau};
use crate::{NodeKindDef, definir_noeud};

fn definition() -> NodeKindDef {
    avec_apercu(
        nouveau("geometrie.tore", "Tore")
            .avec_parametre(flottant("rayon", "Rayon du cercle central", 1.0, 0.001, 1000.0))
            .avec_parametre(flottant("rayon_tube", "Rayon du tube", 0.3, 0.001, 1000.0))
            .avec_parametre(entier("segments", "Segments autour de l'axe (3 à 512)", 48, 3, 512))
            .avec_parametre(entier("sections", "Sections du tube (3 à 256)", 20, 3, 256)),
    )
}

definir_noeud!(definition);
