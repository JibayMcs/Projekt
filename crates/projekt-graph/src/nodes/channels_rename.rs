//! Rename: renames the matching channels by pattern, with a prefix and suffix, or by numbering.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.rename", "channels")
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(3))
        .with_param(ParamDef::new("from", ParamValue::Text("*".into())))
        .with_param(ParamDef::new("to", ParamValue::Text("*".into())))
        .with_param(ParamDef::new("prefix", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("suffix", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("start", ParamValue::Int(1)).range(0.0, 100000.0))
        .with_param(ParamDef::new("digits", ParamValue::Int(1)).range(1.0, 6.0))
}

define_node!(definition);
