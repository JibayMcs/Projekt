//! Animated noise displacement of the points of a point cloud, of a mesh (its vertices) or of
//! Gaussian splats: curl noise or value noise, summed over a few octaves.

use super::geometry_common::{float_param, int_param, new_node, with_preview};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.points_noise")
            .with_input("input", PortType::Geometry)
            .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(2))
            .with_param(float_param("amplitude", 0.1, 0.0, 100.0))
            .with_param(float_param("frequency", 1.5, 0.001, 100.0))
            .with_param(float_param("speed", 0.5, -100.0, 100.0))
            .with_param(int_param("seed", 0, 0, 100_000))
            .with_param(ParamDef::new("axis_amount", ParamValue::Vec3([1.0; 3])).range(-10.0, 10.0))
            .with_param(int_param("octaves", 1, 1, 4)),
    )
}

define_node!(definition);
