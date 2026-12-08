//! Select: keeps the channels whose name matches a pattern (list, `*`, `[1-8]`, `^name`).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.select", "channels")
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("pattern", ParamValue::Text("*".into())))
}

define_node!(definition);
