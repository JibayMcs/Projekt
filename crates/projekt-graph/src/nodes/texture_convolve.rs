//! Convolve: a 3x3 or 5x5 kernel applied to the input (emboss, sharpen, edges, blur), mixed
//! with the input by a strength. The kernel is `k<row><column>` (row and column 0 to 4, the
//! centre being `k22`); a 3x3 kernel uses the inner nine cells only.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("texture.convolve", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("size", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("preset", ParamValue::Int(0)).choices(5))
        .with_param(ParamDef::new("bias", ParamValue::Float(0.0)).range(-1.0, 1.0))
        .with_param(ParamDef::new("strength", ParamValue::Float(1.0)).range(0.0, 1.0));
    for row in 0..5 {
        for column in 0..5 {
            let centre = row == 2 && column == 2;
            let id = format!("k{row}{column}");
            let default = if centre { 1.0 } else { 0.0 };
            def = def.with_param(ParamDef::new(&id, ParamValue::Float(default)).range(-8.0, 8.0));
        }
    }
    def
}

define_node!(definition);
