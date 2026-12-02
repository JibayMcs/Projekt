//! Image of an NDI source of the network, chosen among the discovered sources.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.ndi", "texture")
        .with_output("output", PortType::Texture)
        // Frames received per second, and 1 while the source streams.
        .with_output("channels", PortType::Channels)
        .with_channel("fps")
        .with_channel("connected")
        // Source name (empty: the first one found); an absent source is waited for.
        .with_param(ParamDef::new("source", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("active", ParamValue::Bool(true)))
        .with_param(ParamDef::new("fit", ParamValue::Int(0)).choices(3))
}

define_node!(definition);
