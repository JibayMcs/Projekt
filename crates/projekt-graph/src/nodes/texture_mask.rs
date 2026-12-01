//! Mask: applies a mask texture to the image, as alpha or as a multiplication.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.mask", "Masque", "Texture")
        .with_input("input", PortType::Texture)
        .with_input("mask", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new("mode", "Application", ParamValue::Int(0)).choices(&["Alpha", "Multiplication"]),
        )
        .with_param(ParamDef::new("invert", "Inverser le masque", ParamValue::Bool(false)))
}

define_node!(definition);
