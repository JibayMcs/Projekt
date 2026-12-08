//! 3D text: the outlines of a font extruded in depth, with a bevel.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, ParamDef, ParamValue, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.text")
            .with_param(ParamDef::new("text", ParamValue::Text("Projekt".into())))
            .with_param(ParamDef::new("font", ParamValue::Text(String::new())).file(&["ttf", "otf"]))
            .with_param(float_param("size", 1.0, 0.001, 1000.0))
            .with_param(float_param("depth", 0.25, 0.0001, 1000.0))
            .with_param(float_param("bevel", 0.02, 0.0, 1000.0))
            .with_param(int_param("bevel_segments", 2, 1, 16))
            .with_param(float_param("line_spacing", 1.0, 0.3, 4.0))
            .with_param(ParamDef::new("align", ParamValue::Int(1)).choices(3))
            .with_param(ParamDef::new("center", ParamValue::Bool(true)))
            .with_param(int_param("curve_detail", 6, 1, 32)),
    )
}

define_node!(definition);
