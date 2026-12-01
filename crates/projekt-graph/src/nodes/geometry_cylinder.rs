//! Cylinder with a vertical axis, with or without caps.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, ParamDef, ParamValue, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.cylinder", "Cylindre")
            .with_param(float_param("radius", "Rayon", 0.5, 0.001, 1000.0))
            .with_param(float_param("height", "Hauteur", 1.0, 0.001, 1000.0))
            .with_param(int_param("segments", "Segments (3 à 512)", 32, 3, 512))
            .with_param(int_param("divisions", "Divisions en hauteur (1 à 256)", 1, 1, 256))
            .with_param(ParamDef::new("caps", "Bouchons", ParamValue::Bool(true))),
    )
}

define_node!(definition);
