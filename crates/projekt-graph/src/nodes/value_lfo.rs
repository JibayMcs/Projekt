//! Low-frequency oscillator.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("value.lfo", "LFO", "Valeur")
        .with_output("output", PortType::Channels)
        .with_param(
            ParamDef::new("shape", "Forme", ParamValue::Int(0)).choices(&["Sinus", "Triangle", "Carré", "Dent de scie"]),
        )
        .with_param(ParamDef::new("frequency", "Fréquence", ParamValue::Float(1.0)).range(0.0, 100.0).unit("Hz"))
        .with_param(ParamDef::new("amplitude", "Amplitude", ParamValue::Float(1.0)).range(0.0, 10.0))
}

define_node!(definition);
