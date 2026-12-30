//! Trigger: detects a rising crossing of a threshold and produces a pulse
//! or an attack / hold / release envelope.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.trigger", "channels").stateful().with_channel("trigger")
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("channel", ParamValue::Text("valeur".into())))
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.5)))
        .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("duration", ParamValue::Float(0.25)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("attack", ParamValue::Float(0.05)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("hold", ParamValue::Float(0.5)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("release", ParamValue::Float(0.5)).range(0.0, 60.0).unit("s"))
}

define_node!(definition);
