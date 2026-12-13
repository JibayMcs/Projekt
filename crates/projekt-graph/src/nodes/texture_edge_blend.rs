//! Soft edge blending between two overlapping projectors: a ramp on each side of the image,
//! with gamma compensation and an optional display of the blend zones.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.edge_blend", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("left", ParamValue::Float(0.0)).range(0.0, 0.5))
        .with_param(ParamDef::new("right", ParamValue::Float(0.0)).range(0.0, 0.5))
        .with_param(ParamDef::new("top", ParamValue::Float(0.0)).range(0.0, 0.5))
        .with_param(ParamDef::new("bottom", ParamValue::Float(0.0)).range(0.0, 0.5))
        .with_param(ParamDef::new("curve", ParamValue::Float(1.0)).range(0.1, 4.0))
        .with_param(ParamDef::new("gamma", ParamValue::Float(2.2)).range(1.0, 3.0))
        .with_param(ParamDef::new("black_level", ParamValue::Float(0.0)).range(0.0, 0.2))
        .with_param(ParamDef::new("show_zones", ParamValue::Bool(false)))
}

define_node!(definition);
