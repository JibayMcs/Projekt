//! Fusion : plusieurs géométries réunies en un seul maillage (les instances de chaque entrée
//! sont appliquées aux sommets, leur couleur n'est pas conservée).

use super::geometrie_commun::{avec_apercu, nouveau};
use crate::{NodeKindDef, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    avec_apercu(
        nouveau("geometrie.fusion", "Fusion")
            .avec_entree("a", PortType::Geometrie)
            .avec_entree_optionnelle("b", PortType::Geometrie)
            .avec_entree_optionnelle("c", PortType::Geometrie)
            .avec_entree_optionnelle("d", PortType::Geometrie),
    )
}

definir_noeud!(definition);
