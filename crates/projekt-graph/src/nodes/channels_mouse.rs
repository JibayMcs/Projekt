//! Mouse: normalised pointer position and buttons over the output window.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.mouse", "channels")
        .with_channel("x")
        .with_channel("y")
        .with_channel("left")
        .with_channel("right")
        .with_channel("middle")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("invert_y", ParamValue::Bool(false)))
}

define_node!(definition);
