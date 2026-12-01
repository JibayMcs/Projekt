//! Smooth 1D noise, deterministic as a function of time.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.noise", "channels").with_channel("noise")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("speed", ParamValue::Float(0.5)).range(0.0, 100.0).unit("Hz"))
        .with_param(ParamDef::new("amplitude", ParamValue::Float(1.0)).range(0.0, 10.0))
        .with_param(ParamDef::new("seed", ParamValue::Int(0)).range(0.0, 10000.0))
}

define_node!(definition);
