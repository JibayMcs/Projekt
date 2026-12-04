//! Ableton control: channels sent as MIDI to the Projekt Link Control plugin of an Ableton slot
//! (over Projekt Link, no MIDI port), with the mapping rows of `channels.midi_out`.

use super::channels_midi_out::{ROWS, mapping_rows};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    let def = NodeKindDef::new("ableton.control", "ableton")
        // Optional: unlinking it must still evaluate the node, which then releases its notes.
        .with_optional_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("slot", ParamValue::Int(1)).range(1.0, 16.0))
        .with_param(ParamDef::new("solo", ParamValue::Int(0)).range(0.0, ROWS as f32))
        .with_param(ParamDef::new("max_rate", ParamValue::Float(60.0)).range(1.0, 1000.0).unit("Hz"))
        .with_param(ParamDef::new("deadband", ParamValue::Float(0.0)).range(0.0, 0.5))
        .with_param(ParamDef::new("note_length", ParamValue::Float(100.0)).range(1.0, 10000.0).unit("ms"));
    mapping_rows(def)
}

define_node!(definition);
