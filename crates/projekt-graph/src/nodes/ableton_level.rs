//! Ableton level: RMS and peak levels of an Ableton slot.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("ableton.level", "ableton").with_channel("rms").with_channel("peak")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("slot", ParamValue::Int(1)).range(1.0, 16.0))
}

define_node!(definition);
