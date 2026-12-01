//! Gradient between two colors: linear, radial or angular.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.gradient", "texture")
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("shape", ParamValue::Int(0)).choices(3))
        .with_param(ParamDef::new("color_a", ParamValue::Color([0.0, 0.0, 0.0, 1.0])))
        .with_param(ParamDef::new("color_b", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(
            ParamDef::new("midpoint", ParamValue::Float(0.5)).range(0.0, 1.0),
        )
        .with_param(
            ParamDef::new("angle", ParamValue::Float(0.0)).range(-360.0, 360.0).unit("°"),
        )
        .with_param(ParamDef::new("center", ParamValue::Vec2([0.5, 0.5])).range(0.0, 1.0))
        .with_param(ParamDef::new("repeat", ParamValue::Int(1)).range(1.0, 64.0))
}

define_node!(definition);
