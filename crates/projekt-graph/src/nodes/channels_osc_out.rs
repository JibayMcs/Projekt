//! OSC output: sends the channels of its input to an address and a port, when they change.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.osc_out", "channels")
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("host", ParamValue::Text("127.0.0.1".into())))
        .with_param(ParamDef::new("port", ParamValue::Int(9001)).range(1.0, 65535.0))
        .with_param(ParamDef::new("prefix", ParamValue::Text("/projekt".into())))
        .with_param(ParamDef::new("max_rate", ParamValue::Float(60.0)).range(1.0, 1000.0).unit("Hz"))
}

define_node!(definition);
