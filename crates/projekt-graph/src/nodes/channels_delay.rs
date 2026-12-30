//! Delay: each channel comes out late, by a time in seconds or in beats (bounded buffer).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.delay", "channels").stateful()
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("delay", ParamValue::Float(0.5)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("beats", ParamValue::Float(1.0)).range(0.0, 64.0).unit("beats"))
        .with_param(ParamDef::new("tempo", ParamValue::Float(120.0)).range(1.0, 400.0).unit("BPM"))
}

define_node!(definition);
