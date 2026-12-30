//! Spring: damped spring that follows each channel of the input (stiffness, damping, mass).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.spring", "channels").stateful()
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("stiffness", ParamValue::Float(100.0)).range(0.0, 100000.0))
        .with_param(ParamDef::new("damping", ParamValue::Float(20.0)).range(0.0, 10000.0))
        .with_param(ParamDef::new("mass", ParamValue::Float(1.0)).range(0.001, 10000.0))
}

define_node!(definition);
