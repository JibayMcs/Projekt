//! Cue list player: publishes the current cue and the progress of its fade, and triggers the
//! next or the previous cue on a rising edge (parameter, input channel, MIDI through
//! `channels.midi_in`).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.cue", "channels")
        .with_channel("cue")
        .with_channel("progress")
        .with_channel("fading")
        .with_channel("count")
        .with_optional_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("next", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("previous", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("next_channel", ParamValue::Text("next".into())))
        .with_param(ParamDef::new("previous_channel", ParamValue::Text("previous".into())))
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.5)).range(0.0, 1.0))
}

define_node!(definition);
