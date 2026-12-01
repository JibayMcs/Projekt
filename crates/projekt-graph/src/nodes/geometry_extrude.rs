//! Extrusion of a closed 2D shape (circle, polygon, text outline) along Z, with a bevel.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.extrude")
            .with_input("shape", PortType::Geometry)
            .with_param(float_param("depth", 0.3, 0.0001, 1000.0))
            .with_param(float_param("bevel", 0.0, 0.0, 1000.0))
            .with_param(int_param("bevel_segments", 1, 1, 16))
            .with_param(float_param("smooth_angle", 40.0, 0.0, 180.0)),
    )
}

define_node!(definition);
