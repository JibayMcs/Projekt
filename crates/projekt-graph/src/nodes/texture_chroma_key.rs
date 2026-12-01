//! Chroma key: makes the pixels close to a key color transparent.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.chroma_key", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("color", ParamValue::Color([0.0, 1.0, 0.0, 1.0])))
        .with_param(ParamDef::new("tolerance", ParamValue::Float(0.2)).range(0.0, 1.0))
        .with_param(ParamDef::new("softness", ParamValue::Float(0.1)).range(0.0, 1.0))
        .with_param(
            ParamDef::new("spill", ParamValue::Float(0.5)).range(0.0, 1.0),
        )
        .with_param(ParamDef::new("invert", ParamValue::Bool(false)))
        .with_param(
            ParamDef::new("output_mode", ParamValue::Int(0)).choices(2),
        )
}

define_node!(definition);
