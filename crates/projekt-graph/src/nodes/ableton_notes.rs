//! Ableton notes: notes played on an Ableton slot, as an envelope or as a hit.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("ableton.notes", "ableton").with_channel("value").with_channel("velocity").with_channel("note")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("slot", ParamValue::Int(1)).range(1.0, 16.0))
        .with_param(ParamDef::new("note", ParamValue::Int(-1)).range(-1.0, 127.0))
        .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("attack", ParamValue::Float(0.05)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("release", ParamValue::Float(0.5)).range(0.0, 60.0).unit("s"))
}

define_node!(definition);
