//! Math: a per-pixel operation on the input `a`, with a second input `b` or, when `b` is not
//! connected, the constant `value`.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.math", "texture")
        .with_input("a", PortType::Texture)
        .with_optional_input("b", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("operation", ParamValue::Int(0)).choices(9))
        .with_param(ParamDef::new("value", ParamValue::Float(1.0)).range(-16.0, 16.0))
        .with_param(ParamDef::new("low", ParamValue::Float(0.0)).range(-16.0, 16.0))
        .with_param(ParamDef::new("high", ParamValue::Float(1.0)).range(-16.0, 16.0))
}

define_node!(definition);
