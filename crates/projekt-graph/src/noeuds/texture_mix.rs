//! Mélange de deux textures.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.mix", "Mélange", "Texture")
        .avec_entree("a", PortType::Texture)
        .avec_entree("b", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("facteur", "Facteur", ParamValue::Float(0.5)).plage(0.0, 1.0))
}

definir_noeud!(definition);
