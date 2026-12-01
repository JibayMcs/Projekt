//! Low-frequency oscillator.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("value.lfo", "value")
        .with_output("output", PortType::Channels)
        .with_param(
            ParamDef::new("shape", ParamValue::Int(0)).choices(4),
        )
        .with_param(ParamDef::new("frequency", ParamValue::Float(1.0)).range(0.0, 100.0).unit("Hz"))
        .with_param(ParamDef::new("amplitude", ParamValue::Float(1.0)).range(0.0, 10.0))
}

define_node!(definition);
