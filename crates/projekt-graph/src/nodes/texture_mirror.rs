//! Mirror (horizontal, vertical, both) and kaleidoscope of a texture.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.mirror", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(4))
        .with_param(ParamDef::new("segments", ParamValue::Int(6)).range(2.0, 32.0))
        .with_param(ParamDef::new("angle", ParamValue::Float(0.0)).range(-360.0, 360.0).unit("°"))
        .with_param(ParamDef::new("center", ParamValue::Vec2([0.5, 0.5])).range(0.0, 1.0))
}

define_node!(definition);
