//! Cube (or cuboid) whose faces can be subdivided.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.cube")
            .with_param(float_param("size_x", 1.0, 0.001, 1000.0))
            .with_param(float_param("size_y", 1.0, 0.001, 1000.0))
            .with_param(float_param("size_z", 1.0, 0.001, 1000.0))
            .with_param(int_param("divisions", 1, 1, 256)),
    )
}

define_node!(definition);
