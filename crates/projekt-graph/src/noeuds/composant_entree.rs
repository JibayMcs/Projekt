//! Entrée d'un composant : son nom est celui du port du composant, son type est réglable.
//! Sa sortie (`sortie`, du type choisi) mène vers les nœuds du sous-graphe.

use crate::{NodeKindDef, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new(crate::composant::KIND_ENTREE, "Entrée de composant", "Composant")
        .avec_parametre(crate::composant::parametre_type())
        .structurel()
}

definir_noeud!(definition);
