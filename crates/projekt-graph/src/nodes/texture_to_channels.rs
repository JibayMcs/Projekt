//! Texture to channels: average color, luminance and brightest point of an image region.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.to_channels", "channels").stateful_when_positive("smoothing")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("x", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("y", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("width", ParamValue::Float(1.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("height", ParamValue::Float(1.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("smoothing", ParamValue::Float(0.0)).range(0.0, 10.0).unit("s"))
}

define_node!(definition);
