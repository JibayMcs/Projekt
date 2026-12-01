//! Outlines: edges (Sobel) or luminance contour lines, in a chosen color.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.outlines", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new("mode", ParamValue::Int(0)).choices(2),
        )
        .with_param(ParamDef::new("thickness", ParamValue::Float(1.0)).range(0.5, 8.0))
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.2)).range(0.0, 1.0))
        .with_param(ParamDef::new("levels", ParamValue::Int(8)).range(1.0, 64.0))
        .with_param(
            ParamDef::new("scroll", ParamValue::Float(0.0)).range(-10.0, 10.0),
        )
        .with_param(ParamDef::new("color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(ParamDef::new("background", ParamValue::Color([0.0, 0.0, 0.0, 1.0])))
}

define_node!(definition);
