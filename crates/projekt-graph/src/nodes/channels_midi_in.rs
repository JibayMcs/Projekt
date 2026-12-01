//! MIDI input: control changes, notes and wheels of a MIDI device as channels.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.midi_in", "channels")
        .with_channel("note")
        .with_channel("velocity")
        .with_channel("gate")
        .with_channel("pitch_bend")
        .with_channel("mod_wheel")
        .with_channel("learned")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("device", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("channel", ParamValue::Int(0)).range(0.0, 16.0))
        .with_param(ParamDef::new("learn", ParamValue::Bool(false)))
        .with_param(ParamDef::new("learned_cc", ParamValue::Int(-1)).range(-1.0, 127.0))
}

define_node!(definition);
