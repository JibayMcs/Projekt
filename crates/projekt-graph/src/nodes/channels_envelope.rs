//! Envelope: gated ADSR on a channel, with its slope and bounded integral.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.envelope", "channels").stateful()
        .with_channel("envelope")
        .with_channel("slope")
        .with_channel("integral")
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("channel", ParamValue::Text("valeur".into())))
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.5)))
        .with_param(ParamDef::new("attack", ParamValue::Float(0.05)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("decay", ParamValue::Float(0.2)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("sustain", ParamValue::Float(0.7)).range(0.0, 1.0))
        .with_param(ParamDef::new("release", ParamValue::Float(0.5)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("bound", ParamValue::Float(1.0)).range(0.0, 1000.0))
}

define_node!(definition);
