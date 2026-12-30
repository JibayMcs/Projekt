//! Counter: counts the rising crossings of a threshold, with reset and modulo.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.counter", "channels").stateful()
        .with_channel("count")
        .with_channel("count_mod")
        .with_input("input", PortType::Channels)
        .with_optional_input("reset", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("channel", ParamValue::Text("valeur".into())))
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.5)))
        .with_param(ParamDef::new("reset_button", ParamValue::Bool(false)))
        .with_param(ParamDef::new("reset_channel", ParamValue::Text("reset".into())))
        .with_param(ParamDef::new("reset_threshold", ParamValue::Float(0.5)))
        .with_param(ParamDef::new("modulo", ParamValue::Int(0)).range(0.0, 1_000_000.0))
}

define_node!(definition);
