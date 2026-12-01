//! Constant: several named channels with a fixed value.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.constant", "Constante", "Canaux")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new(
            "channels",
            "Canaux (nom = valeur, séparés par ;)",
            ParamValue::Text("valeur = 1".into()),
        ))
}

define_node!(definition);
