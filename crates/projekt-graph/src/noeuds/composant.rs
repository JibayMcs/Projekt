//! Composant : un nœud qui contient un sous-graphe (voir `crate::composant`). Ses ports
//! sont définis par les nœuds `composant.entree` et `composant.sortie` qu'il contient.

use crate::{NodeKindDef, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new(crate::composant::KIND_COMPOSANT, "Composant", "Composant").structurel()
}

definir_noeud!(definition);
