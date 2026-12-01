//! Tore d'axe vertical.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.torus", "Tore")
            .with_param(float_param("radius", "Rayon du cercle central", 1.0, 0.001, 1000.0))
            .with_param(float_param("tube_radius", "Rayon du tube", 0.3, 0.001, 1000.0))
            .with_param(int_param("segments", "Segments autour de l'axe (3 à 512)", 48, 3, 512))
            .with_param(int_param("sections", "Sections du tube (3 à 256)", 20, 3, 256)),
    )
}

define_node!(definition);
