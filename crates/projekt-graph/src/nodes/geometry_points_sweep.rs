//! Lidar sweep of a point cloud or of Gaussian splats: a moving scan front (plane, sphere or
//! rotating beam) reveals the points, which stay for a while and then fade out.

use super::geometry_common::{float_param, new_node, with_preview};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.points_sweep")
            .with_input("input", PortType::Geometry)
            .with_param(ParamDef::new("shape", ParamValue::Int(0)).choices(3))
            .with_param(ParamDef::new("axis", ParamValue::Int(1)).choices(3))
            .with_param(ParamDef::new("center", ParamValue::Vec3([0.0; 3])).range(-10000.0, 10000.0))
            .with_param(float_param("speed", 0.25, 0.0, 20.0))
            .with_param(float_param("position", 0.5, 0.0, 1.0))
            .with_param(ParamDef::new("loop_mode", ParamValue::Int(0)).choices(2))
            .with_param(float_param("persistence", 1.0, 0.0, 3600.0).unit("s"))
            .with_param(float_param("fade", 1.0, 0.0, 3600.0).unit("s"))
            .with_param(float_param("head_width", 0.03, 0.0, 1.0))
            .with_param(ParamDef::new("head_color", ParamValue::Color([0.35, 1.0, 0.8, 1.0])))
            .with_param(float_param("noise", 0.0, 0.0, 100.0)),
    )
}

define_node!(definition);
