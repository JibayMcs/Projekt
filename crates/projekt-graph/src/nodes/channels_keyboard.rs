//! Keyboard: chosen keys as channels, in toggle or hold mode.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.keyboard", "channels")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("keys", ParamValue::Text("a s d w space".into())))
        .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(2))
}

define_node!(definition);
