//! Texture transform: position, scale, rotation around a pivot, edge handling.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.transform", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new("position", ParamValue::Vec2([0.0, 0.0]))
                .range(-1.0, 1.0),
        )
        .with_param(ParamDef::new("scale", ParamValue::Float(1.0)).range(0.01, 10.0))
        .with_param(ParamDef::new("scale_x", ParamValue::Float(1.0)).range(0.01, 10.0))
        .with_param(ParamDef::new("scale_y", ParamValue::Float(1.0)).range(0.01, 10.0))
        .with_param(
            ParamDef::new("rotation", ParamValue::Float(0.0)).range(-360.0, 360.0).unit("°"),
        )
        .with_param(
            ParamDef::new("pivot", ParamValue::Vec2([0.5, 0.5])).range(0.0, 1.0),
        )
        .with_param(ParamDef::new(
            "edge",
            ParamValue::Int(0),
        )
        .choices(4))
}

define_node!(definition);
