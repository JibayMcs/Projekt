//! Bloom: bright areas of a texture glow, through a multi-scale blur chain.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.bloom", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.8)).range(0.0, 4.0))
        .with_param(ParamDef::new("knee", ParamValue::Float(0.5)).range(0.0, 1.0))
        .with_param(ParamDef::new("intensity", ParamValue::Float(1.0)).range(0.0, 8.0))
        .with_param(ParamDef::new("radius", ParamValue::Float(0.7)).range(0.0, 1.0))
        .with_param(ParamDef::new("levels", ParamValue::Int(6)).range(5.0, 7.0))
        .with_param(ParamDef::new("hue", ParamValue::Float(0.0)).range(-1.0, 1.0))
        .with_param(ParamDef::new("saturation", ParamValue::Float(1.0)).range(0.0, 2.0))
}

define_node!(definition);
