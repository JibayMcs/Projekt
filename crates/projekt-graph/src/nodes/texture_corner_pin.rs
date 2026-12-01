//! Corner pin: projective warp of a texture onto a free quad (four corners).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.corner_pin", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("top_left", ParamValue::Vec2([0.0, 0.0])).range(-2.0, 3.0))
        .with_param(ParamDef::new("top_right", ParamValue::Vec2([1.0, 0.0])).range(-2.0, 3.0))
        .with_param(ParamDef::new("bottom_right", ParamValue::Vec2([1.0, 1.0])).range(-2.0, 3.0))
        .with_param(ParamDef::new("bottom_left", ParamValue::Vec2([0.0, 1.0])).range(-2.0, 3.0))
        .with_param(ParamDef::new("quality", ParamValue::Int(2)).choices(3))
        .with_param(ParamDef::new("mask", ParamValue::Bool(true)))
}

define_node!(definition);
