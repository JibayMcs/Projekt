//! Remap: moves each pixel of the input to the UV position read in a map (R = u, G = v),
//! mixed with the identity by a strength.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.remap", "texture")
        .with_input("input", PortType::Texture)
        .with_input("map", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("strength", ParamValue::Float(1.0)).range(0.0, 1.0))
}

define_node!(definition);
