//! FXAA antialiasing of an image, in one fullscreen pass.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.antialias", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        // Low, medium, high: length of the search along the edges.
        .with_param(ParamDef::new("quality", ParamValue::Int(1)).choices(3))
        // Local contrast, relative to the brightest neighbor, above which a pixel is an edge.
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.125)).range(0.0, 0.5))
        .with_param(ParamDef::new("intensity", ParamValue::Float(1.0)).range(0.0, 1.0))
}

define_node!(definition);
