//! Mask: applies a mask texture to the image, as alpha or as a multiplication.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.mask", "texture")
        .with_input("input", PortType::Texture)
        .with_input("mask", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new("mode", ParamValue::Int(0)).choices(2),
        )
        .with_param(ParamDef::new("invert", ParamValue::Bool(false)))
}

define_node!(definition);
