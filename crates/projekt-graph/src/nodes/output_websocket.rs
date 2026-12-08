//! Sends the channels of its input to a WebSocket server, as JSON.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("output.websocket", "output")
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("active", ParamValue::Bool(true)))
        .with_param(ParamDef::new("url", ParamValue::Text("ws://127.0.0.1:8080".into())))
        .with_param(ParamDef::new("rate", ParamValue::Float(30.0)).range(1.0, 120.0).unit("Hz"))
}

define_node!(definition);
