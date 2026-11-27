//! Sphère : maillage de sommets (position, normale, uv sans couture).

use super::geometrie_commun::{avec_apercu, entier, flottant, nouveau};
use crate::{NodeKindDef, definir_noeud};

fn definition() -> NodeKindDef {
    avec_apercu(
        nouveau("geometrie.sphere", "Sphère")
            .avec_parametre(flottant("rayon", "Rayon", 1.0, 0.001, 1000.0))
            .avec_parametre(entier("segments", "Segments (méridiens, 3 à 512)", 32, 3, 512))
            .avec_parametre(entier("anneaux", "Anneaux (parallèles, 2 à 512)", 16, 2, 512)),
    )
}

definir_noeud!(definition);
