//! Wave: oscillator whose phase stays continuous when the frequency or the tempo changes, with
//! amplitude and offset, free running or locked to Ableton's beats.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.wave", "channels").stateful_when_bound(&["frequency", "tempo"])
        .with_channel("wave")
        .with_channel("phase")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("shape", ParamValue::Int(0)).choices(5))
        .with_param(ParamDef::new("sync", ParamValue::Int(0)).choices(3))
        .with_param(ParamDef::new("frequency", ParamValue::Float(1.0)).range(0.0, 1000.0))
        .with_param(ParamDef::new("tempo", ParamValue::Float(120.0)).range(1.0, 400.0).unit("BPM"))
        .with_param(ParamDef::new("phase", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("amplitude", ParamValue::Float(1.0)).range(-1000000.0, 1000000.0))
        .with_param(ParamDef::new("offset", ParamValue::Float(0.0)).range(-1000000.0, 1000000.0))
        .with_param(ParamDef::new("width", ParamValue::Float(0.1)).range(0.0, 1.0))
}

define_node!(definition);
