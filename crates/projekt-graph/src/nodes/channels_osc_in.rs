//! OSC input: every address received on a UDP port becomes a channel.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.osc_in", "channels")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("port", ParamValue::Int(9000)).range(1.0, 65535.0))
        .with_param(ParamDef::new("filter", ParamValue::Text(String::new())))
}

define_node!(definition);
