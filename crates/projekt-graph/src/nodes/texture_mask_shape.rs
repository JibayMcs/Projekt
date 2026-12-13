//! Drawn mask: a hand-drawn closed polygon (or smooth curve) cuts out a region of the image.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Maximum number of control points of the shape.
pub const MAX_POINTS: usize = 256;

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.mask_shape", "texture")
        .with_optional_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new(
                "points",
                ParamValue::Points(vec![[0.25, 0.25], [0.75, 0.25], [0.75, 0.75], [0.25, 0.75]]),
            )
            .range(-1.0, 2.0)
            .max_points(MAX_POINTS),
        )
        .with_param(ParamDef::new("smooth", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("feather", ParamValue::Float(0.0)).range(0.0, 0.25))
        .with_param(ParamDef::new("invert", ParamValue::Bool(false)))
        .with_param(ParamDef::new("opacity", ParamValue::Float(1.0)).range(0.0, 1.0))
}

define_node!(definition);
