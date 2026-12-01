//! Pattern: periodic shape (sine, triangle, square, ramp, smooth random, written steps) locked to
//! the time, to the beats or to an incoming phase.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.pattern", "channels")
        .with_channel("value")
        .with_channel("step")
        .with_channel("phase")
        .with_optional_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("shape", ParamValue::Int(0)).choices(6))
        .with_param(ParamDef::new("source", ParamValue::Int(0)).choices(4))
        .with_param(ParamDef::new("channel", ParamValue::Text("beats".into())))
        .with_param(ParamDef::new("frequency", ParamValue::Float(1.0)).range(0.0001, 1000.0))
        .with_param(ParamDef::new("tempo", ParamValue::Float(120.0)).range(1.0, 400.0).unit("BPM"))
        .with_param(ParamDef::new("phase_offset", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("min", ParamValue::Float(0.0)).range(-1000.0, 1000.0))
        .with_param(ParamDef::new("max", ParamValue::Float(1.0)).range(-1000.0, 1000.0))
        .with_param(ParamDef::new("width", ParamValue::Float(0.5)).range(0.0, 1.0))
        .with_param(ParamDef::new("steps", ParamValue::Text("0 1 0.5 1".into())))
        .with_param(ParamDef::new("seed", ParamValue::Int(0)).range(0.0, 10000.0))
}

define_node!(definition);
