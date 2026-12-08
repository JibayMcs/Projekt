//! WebSocket input: the messages of a server become channels.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.websocket_in", "channels")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("url", ParamValue::Text("ws://127.0.0.1:8080".into())))
}

define_node!(definition);
