//! Cylindre d'axe vertical, avec ou sans bouchons.

use super::geometrie_commun::{avec_apercu, entier, flottant, nouveau};
use crate::{NodeKindDef, ParamDef, ParamValue, definir_noeud};

fn definition() -> NodeKindDef {
    avec_apercu(
        nouveau("geometrie.cylindre", "Cylindre")
            .avec_parametre(flottant("rayon", "Rayon", 0.5, 0.001, 1000.0))
            .avec_parametre(flottant("hauteur", "Hauteur", 1.0, 0.001, 1000.0))
            .avec_parametre(entier("segments", "Segments (3 à 512)", 32, 3, 512))
            .avec_parametre(entier("divisions", "Divisions en hauteur (1 à 256)", 1, 1, 256))
            .avec_parametre(ParamDef::new("bouchons", "Bouchons", ParamValue::Bool(true))),
    )
}

definir_noeud!(definition);
