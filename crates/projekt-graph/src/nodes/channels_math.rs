//! Channel math: operation between the channels of an input and an operand (input `b` or
//! param), or transformation (range, absolute value).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.math", "channels")
        .with_optional_input("a", PortType::Channels)
        .with_optional_input("b", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(
            ParamDef::new("operation", ParamValue::Int(0)).choices(9),
        )
        .with_param(ParamDef::new("operand", ParamValue::Float(1.0)))
        .with_param(ParamDef::new("input_min", ParamValue::Float(0.0)))
        .with_param(ParamDef::new("input_max", ParamValue::Float(1.0)))
        .with_param(ParamDef::new("output_min", ParamValue::Float(0.0)))
        .with_param(ParamDef::new("output_max", ParamValue::Float(1.0)))
        .with_param(ParamDef::new("association", ParamValue::Int(0)).choices(3))
        .with_param(ParamDef::new("b_channel", ParamValue::Text(String::new())))
}

define_node!(definition);
