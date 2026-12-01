//! Ableton macros: the eight macros of an Ableton slot.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("ableton.macros", "Ableton macros", "Ableton").with_channel("macro1").with_channel("macro2").with_channel("macro3").with_channel("macro4").with_channel("macro5").with_channel("macro6").with_channel("macro7").with_channel("macro8")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("slot", "Slot Ableton", ParamValue::Int(1)).range(1.0, 16.0))
}

define_node!(definition);
