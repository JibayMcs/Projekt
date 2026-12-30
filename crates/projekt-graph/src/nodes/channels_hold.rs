//! Hold: samples the input channels on a rising edge of a trigger channel and keeps the values.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.hold", "channels").stateful()
        .with_input("input", PortType::Channels)
        .with_optional_input("trigger", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("channel", ParamValue::Text("trigger".into())))
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.5)))
        .with_param(ParamDef::new("sample", ParamValue::Bool(false)))
}

define_node!(definition);
