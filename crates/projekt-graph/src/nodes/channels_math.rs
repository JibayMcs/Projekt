//! Channel math: operation between the channels of an input and an operand (input `b` or
//! param), or transformation (range, absolute value).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.math", "Maths", "Canaux")
        .with_optional_input("a", PortType::Channels)
        .with_optional_input("b", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(
            ParamDef::new("operation", "Opération", ParamValue::Int(0)).choices(&[
                "Addition",
                "Soustraction",
                "Multiplication",
                "Division",
                "Minimum",
                "Maximum",
                "Plage (entrée vers sortie)",
                "Puissance",
                "Valeur absolue",
            ]),
        )
        .with_param(ParamDef::new("operand", "Opérande (sans entrée b)", ParamValue::Float(1.0)))
        .with_param(ParamDef::new("input_min", "Plage d'entrée : min", ParamValue::Float(0.0)))
        .with_param(ParamDef::new("input_max", "Plage d'entrée : max", ParamValue::Float(1.0)))
        .with_param(ParamDef::new("output_min", "Plage de sortie : min", ParamValue::Float(0.0)))
        .with_param(ParamDef::new("output_max", "Plage de sortie : max", ParamValue::Float(1.0)))
}

define_node!(definition);
