//! HTTP input: a small local server whose `/channels` requests drive channels.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.http_in", "channels")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("port", ParamValue::Int(9100)).range(1.0, 65535.0))
        // Off: only this machine can send (127.0.0.1). On: any machine of the local network (a phone).
        .with_param(ParamDef::new("network", ParamValue::Bool(false)))
}

define_node!(definition);
