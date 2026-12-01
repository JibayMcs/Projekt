//! Constant: several named channels with a fixed value.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.constant", "channels")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new(
            "channels",
            ParamValue::Text("valeur = 1".into()),
        ))
}

define_node!(definition);
