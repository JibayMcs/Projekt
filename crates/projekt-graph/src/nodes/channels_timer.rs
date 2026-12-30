//! Timer: a countable duration (or a list of segments) started, stopped and reset by buttons or
//! channels, with optional looping.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.timer", "channels").stateful()
        .with_channel("progress")
        .with_channel("time")
        .with_channel("done")
        .with_channel("loops")
        .with_channel("segment")
        .with_channel("segment_progress")
        .with_optional_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("duration", ParamValue::Float(10.0)).range(0.001, 86400.0).unit("s"))
        .with_param(ParamDef::new("segments", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("loop", ParamValue::Bool(false)))
        .with_param(ParamDef::new("autostart", ParamValue::Bool(false)))
        .with_param(ParamDef::new("start", ParamValue::Bool(false)))
        .with_param(ParamDef::new("stop", ParamValue::Bool(false)))
        .with_param(ParamDef::new("reset", ParamValue::Bool(false)))
        .with_param(ParamDef::new("start_channel", ParamValue::Text("start".into())))
        .with_param(ParamDef::new("stop_channel", ParamValue::Text("stop".into())))
        .with_param(ParamDef::new("reset_channel", ParamValue::Text("reset".into())))
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.5)))
}

define_node!(definition);
