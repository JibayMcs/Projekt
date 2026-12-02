//! Merge: gathers the channels of up to four inputs, optionally prefixed to avoid duplicates.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.merge", "channels")
        .with_optional_input("input_0", PortType::Channels)
        .with_optional_input("input_1", PortType::Channels)
        .with_optional_input("input_2", PortType::Channels)
        .with_optional_input("input_3", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("prefix", ParamValue::Bool(false)))
}

define_node!(definition);
