//! Point cloud import: points (or a photogrammetry mesh) of a PLY, XYZ, PTS, CSV, LAS or LAZ
//! file.

use super::geometry_common::{with_preview, float_param, int_param, new_node};
use crate::{NodeKindDef, ParamDef, ParamValue, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.import_point_cloud")
            .with_param(ParamDef::new("file", ParamValue::Text(String::new())).file(&["ply", "xyz", "pts", "txt", "csv", "las", "laz"]))
            .with_param(ParamDef::new("center", ParamValue::Bool(true)))
            .with_param(ParamDef::new("normalize", ParamValue::Bool(true)))
            .with_param(float_param("size", 1.0, 0.0001, 10000.0))
            .with_param(ParamDef::new("up_axis", ParamValue::Int(0)).choices(3))
            .with_param(int_param("max_points", 2_000_000, 0, 8_000_000)),
    )
}

define_node!(definition);
