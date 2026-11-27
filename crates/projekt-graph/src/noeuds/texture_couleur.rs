//! Couleur unie.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.couleur", "Couleur", "Texture")
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("couleur", "Couleur", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0])))
}

definir_noeud!(definition);
