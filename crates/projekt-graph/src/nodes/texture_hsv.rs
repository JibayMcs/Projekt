//! Hue, saturation and value adjustment, with a colorize mode.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.hsv", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("hue", ParamValue::Float(0.0)).range(-1.0, 1.0))
        .with_param(ParamDef::new("saturation", ParamValue::Float(1.0)).range(0.0, 4.0))
        .with_param(ParamDef::new("value", ParamValue::Float(1.0)).range(0.0, 4.0))
        .with_param(ParamDef::new("colorize", ParamValue::Bool(false)))
}

define_node!(definition);
