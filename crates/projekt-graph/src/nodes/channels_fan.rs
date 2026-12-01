//! Fan: fan out (an index becomes N channels 0/1) or fan in (N channels become an index).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.fan", "channels")
        .with_optional_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("count", ParamValue::Int(4)).range(1.0, 64.0))
        .with_param(ParamDef::new("index", ParamValue::Float(0.0)).range(-1.0, 63.0))
        .with_param(ParamDef::new("prefix", ParamValue::Text("fan".into())))
}

define_node!(definition);
