//! Smoothing: rise and fall lag, then a low-pass filter.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.smoothing", "Lissage", "Canaux")
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("rise", "Lag de montée", ParamValue::Float(0.0)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("fall", "Lag de descente", ParamValue::Float(0.0)).range(0.0, 60.0).unit("s"))
        .with_param(
            ParamDef::new("low_pass", "Passe-bas (0 = désactivé)", ParamValue::Float(0.0)).range(0.0, 1000.0).unit("Hz"),
        )
}

define_node!(definition);
