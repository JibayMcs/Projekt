//! Composite of two textures with a blend mode.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.composite", "texture")
        .with_input("bottom", PortType::Texture)
        .with_input("top", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(9))
        .with_param(ParamDef::new("opacity", ParamValue::Float(1.0)).range(0.0, 1.0))
}

define_node!(definition);
