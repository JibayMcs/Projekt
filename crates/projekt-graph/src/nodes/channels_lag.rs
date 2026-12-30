//! Lag: exponential delay with separate rise and fall times, and a maximum speed in each
//! direction (what `channels.smoothing` does not have).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.lag", "channels").stateful()
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("rise", ParamValue::Float(0.2)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("fall", ParamValue::Float(0.2)).range(0.0, 60.0).unit("s"))
        .with_param(ParamDef::new("max_rise", ParamValue::Float(0.0)).range(0.0, 1000000.0).unit("/s"))
        .with_param(ParamDef::new("max_fall", ParamValue::Float(0.0)).range(0.0, 1000000.0).unit("/s"))
}

define_node!(definition);
