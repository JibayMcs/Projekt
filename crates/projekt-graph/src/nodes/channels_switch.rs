//! Switch: chooses one of four channel inputs by an index, with an optional crossfade.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.switch", "channels").stateful_when_positive("fade")
        .with_optional_input("input_0", PortType::Channels)
        .with_optional_input("input_1", PortType::Channels)
        .with_optional_input("input_2", PortType::Channels)
        .with_optional_input("input_3", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("index", ParamValue::Float(0.0)).range(0.0, 3.0))
        .with_param(ParamDef::new("fade", ParamValue::Float(0.0)).range(0.0, 60.0).unit("s"))
}

define_node!(definition);
