//! Color adjustments of a texture: input levels, gamma, brightness, contrast,
//! saturation, hue, inversion and opacity.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.levels", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("brightness", ParamValue::Float(0.0)).range(-1.0, 1.0))
        .with_param(ParamDef::new("contrast", ParamValue::Float(0.0)).range(-1.0, 1.0))
        .with_param(ParamDef::new("gamma", ParamValue::Float(1.0)).range(0.1, 10.0))
        .with_param(ParamDef::new("saturation", ParamValue::Float(1.0)).range(0.0, 2.0))
        .with_param(
            ParamDef::new("hue", ParamValue::Float(0.0)).range(-180.0, 180.0).unit("°"),
        )
        .with_param(ParamDef::new("invert", ParamValue::Bool(false)))
        .with_param(ParamDef::new("opacity", ParamValue::Float(1.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("black", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("white", ParamValue::Float(1.0)).range(0.0, 1.0))
}

define_node!(definition);
