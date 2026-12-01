//! Clock: time, beats and bars derived from a tempo and a time signature.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.clock", "Horloge", "Canaux").with_channel("time").with_channel("beat").with_channel("bar").with_channel("beat_phase").with_channel("bar_phase")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("tempo", "Tempo", ParamValue::Float(120.0)).range(1.0, 400.0).unit("BPM"))
        .with_param(ParamDef::new("numerator", "Signature : numérateur", ParamValue::Int(4)).range(1.0, 32.0))
        .with_param(
            ParamDef::new("denominator", "Signature : dénominateur (4 = noire)", ParamValue::Int(4)).range(1.0, 32.0),
        )
}

define_node!(definition);
