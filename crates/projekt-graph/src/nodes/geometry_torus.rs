//! Tore d'axe vertical.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.torus")
            .with_param(float_param("radius", 1.0, 0.001, 1000.0))
            .with_param(float_param("tube_radius", 0.3, 0.001, 1000.0))
            .with_param(int_param("segments", 48, 3, 512))
            .with_param(int_param("sections", 20, 3, 256)),
    )
}

define_node!(definition);
