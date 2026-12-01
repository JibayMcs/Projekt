//! Keyframes: animation curve made of keys (time or beats, value, interpolation) stored in a JSON
//! text parameter, read on the project time, on Ableton's transport or on an incoming channel.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Default curve: a linear ramp from 0 to 1 over four time units.
const DEFAULT_KEYS: &str = r#"[{"t":0,"v":0,"i":"linear"},{"t":4,"v":1,"i":"linear"}]"#;

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.keyframes", "channels")
        .with_channel("value")
        .with_channel("time")
        .with_channel("progress")
        .with_optional_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("keys", ParamValue::Text(DEFAULT_KEYS.into())))
        .with_param(ParamDef::new("source", ParamValue::Int(0)).choices(3))
        .with_param(ParamDef::new("unit", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("channel", ParamValue::Text("position".into())))
        .with_param(ParamDef::new("tempo", ParamValue::Float(120.0)).range(1.0, 400.0).unit("BPM"))
        .with_param(ParamDef::new("loop", ParamValue::Bool(false)))
        .with_param(ParamDef::new("offset", ParamValue::Float(0.0)).range(-100000.0, 100000.0))
}

define_node!(definition);
