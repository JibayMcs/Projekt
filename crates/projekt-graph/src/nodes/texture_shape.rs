//! Shape drawn from a signed distance: circle, rectangle, polygon, star or ring.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.shape", "texture")
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("shape", ParamValue::Int(0)).choices(5))
        .with_param(ParamDef::new("size", ParamValue::Vec2([0.5, 0.5])).range(0.0, 4.0))
        .with_param(ParamDef::new("position", ParamValue::Vec2([0.5, 0.5])).range(-1.0, 2.0))
        .with_param(ParamDef::new("rotation", ParamValue::Float(0.0)).range(-360.0, 360.0).unit("°"))
        .with_param(ParamDef::new("corner_radius", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("sides", ParamValue::Int(5)).range(3.0, 32.0))
        .with_param(ParamDef::new("sharpness", ParamValue::Float(0.5)).range(0.0, 1.0))
        .with_param(ParamDef::new("ring_width", ParamValue::Float(0.25)).range(0.0, 1.0))
        .with_param(ParamDef::new("fill", ParamValue::Bool(true)))
        .with_param(ParamDef::new("fill_color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(ParamDef::new("outline_width", ParamValue::Float(0.0)).range(0.0, 0.5))
        .with_param(ParamDef::new("outline_color", ParamValue::Color([0.0, 0.0, 0.0, 1.0])))
        .with_param(ParamDef::new("softness", ParamValue::Float(0.0)).range(0.0, 0.5))
}

define_node!(definition);
