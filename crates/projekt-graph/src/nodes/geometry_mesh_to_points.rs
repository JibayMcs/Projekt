//! Uniform sampling of the surface of a mesh into a colored point cloud; Gaussian splats become
//! points at their centers, point clouds pass through.

use super::geometry_common::{float_param, int_param, new_node, with_preview};
use crate::{NodeKindDef, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.mesh_to_points")
            .with_input("input", PortType::Geometry)
            .with_param(int_param("count", 200_000, 0, 8_000_000))
            .with_param(int_param("seed", 1, 0, 1_000_000))
            .with_param(float_param("jitter", 0.0, 0.0, 100.0)),
    )
}

define_node!(definition);
