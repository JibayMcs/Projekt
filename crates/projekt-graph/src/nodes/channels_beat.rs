//! Beat: tempo without Ableton, from taps (button or channel) or from attack detection.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.beat", "channels").stateful()
        .with_channel("bpm")
        .with_channel("beat")
        .with_channel("bar")
        .with_channel("pulse")
        .with_channel("phase")
        .with_optional_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("source", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("tap", ParamValue::Bool(false)))
        .with_param(ParamDef::new("channel", ParamValue::Text("valeur".into())))
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.5)))
        .with_param(ParamDef::new("bpm", ParamValue::Float(120.0)).range(1.0, 400.0).unit("BPM"))
        .with_param(ParamDef::new("numerator", ParamValue::Int(4)).range(1.0, 32.0))
        .with_param(ParamDef::new("denominator", ParamValue::Int(4)).range(1.0, 32.0))
        .with_param(ParamDef::new("release", ParamValue::Float(0.2)).range(0.0, 10.0).unit("s"))
}

define_node!(definition);
