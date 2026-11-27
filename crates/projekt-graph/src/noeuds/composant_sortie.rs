//! Sortie d'un composant : son nom est celui du port du composant, son type est réglable.
//! Son entrée (`entree`, du type choisi) reçoit ce que le composant expose en sortie.

use crate::{NodeKindDef, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new(crate::composant::KIND_SORTIE, "Sortie de composant", "Composant")
        .avec_parametre(crate::composant::parametre_type())
        .structurel()
}

definir_noeud!(definition);
