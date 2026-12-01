//! Sphere: vertex mesh (position, normal, seamless uv).

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.sphere", "Sphère")
            .with_param(float_param("radius", "Rayon", 1.0, 0.001, 1000.0))
            .with_param(int_param("segments", "Segments (méridiens, 3 à 512)", 32, 3, 512))
            .with_param(int_param("rings", "Anneaux (parallèles, 2 à 512)", 16, 2, 512)),
    )
}

define_node!(definition);
