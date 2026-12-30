//! Texture switch: shows one of eight inputs, chosen by an index, with an optional cross-fade.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("texture.switch", "texture").stateful_when_positive("fade");
    for i in 0..8 {
        def = def.with_optional_input(&format!("input_{i}"), PortType::Texture);
    }
    def.with_output("output", PortType::Texture)
        // Chosen input (a bound channel is rounded to the nearest integer).
        .with_param(ParamDef::new("index", ParamValue::Int(0)).range(0.0, 7.0))
        // Cross-fade duration in seconds when the index changes (0 = cut).
        .with_param(ParamDef::new("fade", ParamValue::Float(0.0)).range(0.0, 30.0).unit("s"))
}

define_node!(definition);
