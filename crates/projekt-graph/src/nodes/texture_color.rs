//! Couleur unie.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.color", "texture")
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("color", ParamValue::Color([0.0, 0.0, 0.0, 1.0])))
}

define_node!(definition);
