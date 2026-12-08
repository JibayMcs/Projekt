//! Gaussian splat import: a 3DGS `.ply` (INRIA layout), an antimatter15 `.splat` or a Niantic
//! `.spz` file, output as a geometry with splats only (drawn by `texture.render3d`).

use super::geometry_common::{float_param, int_param, new_node, with_preview};
use crate::{NodeKindDef, ParamDef, ParamValue, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.import_splats")
            .with_param(ParamDef::new("file", ParamValue::Text(String::new())).file(&["ply", "splat", "spz"]))
            .with_param(ParamDef::new("center", ParamValue::Bool(true)))
            .with_param(ParamDef::new("normalize", ParamValue::Bool(true)))
            .with_param(float_param("size", 2.0, 0.0001, 10000.0))
            // 0: Y up, 1: Z up, 2: Y down (the frame of the scenes trained from photos), 3: detected.
            .with_param(ParamDef::new("up_axis", ParamValue::Int(3)).choices(4))
            .with_param(int_param("max_splats", 3_000_000, 1, 8_000_000))
            .with_param(int_param("sh_degree", 3, 0, 3))
            .with_param(float_param("scale_multiplier", 1.0, 0.0, 10.0))
            .with_param(float_param("opacity_multiplier", 1.0, 0.0, 10.0)),
    )
}

define_node!(definition);
