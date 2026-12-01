//! Sphere: vertex mesh (position, normal, seamless uv).

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.sphere")
            .with_param(float_param("radius", 1.0, 0.001, 1000.0))
            .with_param(int_param("segments", 32, 3, 512))
            .with_param(int_param("rings", 16, 2, 512)),
    )
}

define_node!(definition);
