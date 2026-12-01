//! Limit: bounds each channel (clamp, loop or mirror) and quantises it to a step.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.limit", "channels")
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(3))
        .with_param(ParamDef::new("min", ParamValue::Float(0.0)).range(-1000000.0, 1000000.0))
        .with_param(ParamDef::new("max", ParamValue::Float(1.0)).range(-1000000.0, 1000000.0))
        .with_param(ParamDef::new("step", ParamValue::Float(0.0)).range(0.0, 1000000.0))
}

define_node!(definition);
