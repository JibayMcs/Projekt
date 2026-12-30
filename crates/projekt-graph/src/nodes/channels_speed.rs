//! Speed: integrates each input channel over time (the input is a speed), with limits and reset.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.speed", "channels").stateful()
        .with_input("input", PortType::Channels)
        .with_optional_input("reset", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("limit", ParamValue::Int(0)).choices(4))
        .with_param(ParamDef::new("min", ParamValue::Float(0.0)).range(-1000000.0, 1000000.0))
        .with_param(ParamDef::new("max", ParamValue::Float(1.0)).range(-1000000.0, 1000000.0))
        .with_param(ParamDef::new("initial", ParamValue::Float(0.0)).range(-1000000.0, 1000000.0))
        .with_param(ParamDef::new("reset_button", ParamValue::Bool(false)))
        .with_param(ParamDef::new("reset_channel", ParamValue::Text("reset".into())))
        .with_param(ParamDef::new("reset_threshold", ParamValue::Float(0.5)))
}

define_node!(definition);
