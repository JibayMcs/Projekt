//! Channels to texture: bars, curve or raw values, one column per channel or a scrolling history.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.to_texture", "channels").stateful_when_positive("layout")
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("channels", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("layout", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("display", ParamValue::Int(0)).choices(3))
        .with_param(ParamDef::new("history", ParamValue::Int(256)).range(2.0, 2048.0))
        .with_param(ParamDef::new("window", ParamValue::Float(5.0)).range(0.05, 600.0).unit("s"))
        .with_param(ParamDef::new("min", ParamValue::Float(0.0)).range(-100000.0, 100000.0))
        .with_param(ParamDef::new("max", ParamValue::Float(1.0)).range(-100000.0, 100000.0))
        .with_param(ParamDef::new("thickness", ParamValue::Float(0.02)).range(0.001, 0.5))
        .with_param(ParamDef::new("color", ParamValue::Color([0.2, 0.9, 1.0, 1.0])))
}

define_node!(definition);
