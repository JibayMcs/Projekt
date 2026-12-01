//! Logic: boolean operations and comparisons between channels or with a constant, with hold.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.logic", "channels")
        .with_channel("result")
        .with_channel("held")
        .with_input("a", PortType::Channels)
        .with_optional_input("b", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("channel_a", ParamValue::Text("valeur".into())))
        .with_param(ParamDef::new("channel_b", ParamValue::Text("valeur".into())))
        .with_param(ParamDef::new("operation", ParamValue::Int(0)).choices(8))
        .with_param(ParamDef::new("constant", ParamValue::Float(0.5)))
        .with_param(ParamDef::new("high", ParamValue::Float(1.0)))
        .with_param(ParamDef::new("tolerance", ParamValue::Float(0.001)).range(0.0, 1.0))
        .with_param(ParamDef::new("hold", ParamValue::Bool(false)))
}

define_node!(definition);
