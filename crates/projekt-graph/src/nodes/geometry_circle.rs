//! Circle, arc or regular polygon (XY plane), filled or as an outline, optionally helical.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, ParamDef, ParamValue, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.circle")
            .with_param(ParamDef::new("kind", ParamValue::Int(0)).choices(2))
            .with_param(float_param("radius", 1.0, 0.0001, 1000.0))
            .with_param(int_param("segments", 48, 3, 1024))
            .with_param(int_param("sides", 5, 3, 64))
            .with_param(float_param("start_angle", 0.0, -36000.0, 36000.0))
            .with_param(float_param("sweep_angle", 360.0, 0.1, 36000.0))
            .with_param(float_param("rise", 0.0, -1000.0, 1000.0))
            .with_param(ParamDef::new("render", ParamValue::Int(0)).choices(3))
            .with_param(float_param("thickness", 0.05, 0.0001, 1000.0)),
    )
}

define_node!(definition);
