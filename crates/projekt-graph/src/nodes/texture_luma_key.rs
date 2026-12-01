//! Luma key: makes pixels that are too dark or too bright transparent.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.luma_key", "Incrustation luminance", "Texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("low", "Luma bas (0 à 1)", ParamValue::Float(0.1)).range(0.0, 1.0))
        .with_param(ParamDef::new("high", "Luma haut (0 à 1)", ParamValue::Float(1.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("softness", "Douceur (0 à 1)", ParamValue::Float(0.05)).range(0.0, 1.0))
        .with_param(ParamDef::new("invert", "Inverser la sélection", ParamValue::Bool(false)))
}

define_node!(definition);
