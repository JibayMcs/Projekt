//! Trail: history of the input channels over the last seconds, as a texture (one row per channel,
//! one column per instant), and the minimum, maximum and mean of each channel over that window.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.trail", "channels").stateful()
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Texture)
        .with_output("stats", PortType::Channels)
        .with_param(ParamDef::new("window", ParamValue::Float(5.0)).range(0.05, 600.0).unit("s"))
        .with_param(ParamDef::new("samples", ParamValue::Int(256)).range(2.0, 2048.0))
}

define_node!(definition);
