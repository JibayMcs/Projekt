//! Polyline: points given as text, or a straight segment from A to B cut into N parts.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, ParamDef, ParamValue, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.line")
            .with_param(ParamDef::new("source", ParamValue::Int(0)).choices(2))
            .with_param(ParamDef::new("points", ParamValue::Text("-1 0 0\n-0.5 0.6 0\n0 0 0\n0.5 -0.6 0\n1 0 0".into())))
            .with_param(ParamDef::new("closed", ParamValue::Bool(false)))
            .with_param(ParamDef::new("a", ParamValue::Vec3([-1.0, 0.0, 0.0])))
            .with_param(ParamDef::new("b", ParamValue::Vec3([1.0, 0.0, 0.0])))
            .with_param(int_param("segments", 8, 1, 4096))
            .with_param(ParamDef::new("render", ParamValue::Int(0)).choices(3))
            .with_param(float_param("width", 0.05, 0.0001, 1000.0))
            .with_param(int_param("radial_segments", 8, 3, 64))
            .with_param(ParamDef::new("facing", ParamValue::Vec3([0.0, 0.0, 1.0]))),
    )
}

define_node!(definition);
