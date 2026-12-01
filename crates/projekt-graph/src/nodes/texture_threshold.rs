//! Threshold: each pixel becomes the low or high color according to its luminance or a channel.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.threshold", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.5)).range(0.0, 1.0))
        .with_param(ParamDef::new("softness", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("low_color", ParamValue::Color([0.0, 0.0, 0.0, 1.0])))
        .with_param(ParamDef::new("high_color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(
            ParamDef::new("channel", ParamValue::Int(0)).choices(5),
        )
}

define_node!(definition);
