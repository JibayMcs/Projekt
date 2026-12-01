//! Mix of two textures.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.mix", "Mélange", "Texture")
        .with_input("a", PortType::Texture)
        .with_input("b", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("factor", "Facteur", ParamValue::Float(0.5)).range(0.0, 1.0))
}

define_node!(definition);
