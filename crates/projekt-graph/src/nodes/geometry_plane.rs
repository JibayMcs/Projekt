//! Subdivided horizontal plane (XZ).

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.plane", "Plan")
            .with_param(float_param("width", "Largeur (X)", 2.0, 0.001, 1000.0))
            .with_param(float_param("depth", "Profondeur (Z)", 2.0, 0.001, 1000.0))
            .with_param(int_param("divisions_x", "Divisions en X (1 à 1024)", 8, 1, 1024))
            .with_param(int_param("divisions_z", "Divisions en Z (1 à 1024)", 8, 1, 1024)),
    )
}

define_node!(definition);
