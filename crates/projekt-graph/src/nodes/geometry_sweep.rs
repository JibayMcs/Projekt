//! Sweep: a profile (circle, or the 2D shape of a Geometry input) moved along a path.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.sweep")
            .with_input("path", PortType::Geometry)
            .with_optional_input("profile", PortType::Geometry)
            .with_param(float_param("radius", 0.1, 0.0001, 1000.0))
            .with_param(int_param("profile_segments", 12, 3, 256))
            .with_param(float_param("scale_start", 1.0, 0.0, 100.0))
            .with_param(float_param("scale_end", 1.0, 0.0, 100.0))
            .with_param(float_param("twist", 0.0, -36000.0, 36000.0))
            .with_param(ParamDef::new("up", ParamValue::Vec3([0.0, 1.0, 0.0])))
            .with_param(ParamDef::new("caps", ParamValue::Bool(true))),
    )
}

define_node!(definition);
