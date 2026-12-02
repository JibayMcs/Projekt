//! Channel mix: each output channel (R, G, B, A) is a weighted sum of the input channels, with
//! an added offset. Presets fill the matrix with permutations, grayscale or inversion.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Matrix coefficients, `xy`: output channel `x` takes input channel `y` (R, G, B, A).
const MATRIX: [&str; 16] = ["rr", "rg", "rb", "ra", "gr", "gg", "gb", "ga", "br", "bg", "bb", "ba", "ar", "ag", "ab", "aa"];
const OFFSETS: [&str; 4] = ["offset_r", "offset_g", "offset_b", "offset_a"];

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("texture.channel_mix", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("preset", ParamValue::Int(0)).choices(7));
    for id in MATRIX {
        // Identity by default: the diagonal is 1.
        let diagonal = id.as_bytes()[0] == id.as_bytes()[1];
        let default = if diagonal { 1.0 } else { 0.0 };
        def = def.with_param(ParamDef::new(id, ParamValue::Float(default)).range(-4.0, 4.0));
    }
    for id in OFFSETS {
        def = def.with_param(ParamDef::new(id, ParamValue::Float(0.0)).range(-1.0, 1.0));
    }
    def
}

define_node!(definition);
