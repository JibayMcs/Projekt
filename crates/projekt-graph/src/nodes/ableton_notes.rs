//! Ableton notes: notes played on an Ableton slot, as an envelope or as a hit.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("ableton.notes", "Ableton notes", "Ableton").with_channel("value").with_channel("velocity").with_channel("note")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("slot", "Slot Ableton", ParamValue::Int(1)).range(1.0, 16.0))
        .with_param(ParamDef::new("note", "Note (-1 = toutes)", ParamValue::Int(-1)).range(-1.0, 127.0))
        .with_param(ParamDef::new("mode", "Mode", ParamValue::Int(0)).choices(&["Enveloppe", "Frappe"]))
        .with_param(ParamDef::new("attack", "Attaque", ParamValue::Float(0.05)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("release", "Relâche", ParamValue::Float(0.5)).range(0.0, 60.0).unit("s"))
}

define_node!(definition);
