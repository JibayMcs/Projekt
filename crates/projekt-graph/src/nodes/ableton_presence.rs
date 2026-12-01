//! Ableton presence: tells whether the Projekt Link plugin of an Ableton slot is connected.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("ableton.presence", "Ableton présence", "Ableton").with_channel("presence")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("slot", "Slot Ableton", ParamValue::Int(1)).range(1.0, 16.0))
}

define_node!(definition);
