//! Cube (or cuboid) whose faces can be subdivided.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.cube", "Cube")
            .with_param(float_param("size_x", "Taille X", 1.0, 0.001, 1000.0))
            .with_param(float_param("size_y", "Taille Y", 1.0, 0.001, 1000.0))
            .with_param(float_param("size_z", "Taille Z", 1.0, 0.001, 1000.0))
            .with_param(int_param("divisions", "Divisions par face (1 à 256)", 1, 1, 256)),
    )
}

define_node!(definition);
