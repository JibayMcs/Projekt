//! Explosion or implosion of the points of a point cloud, of a mesh (its vertices) or of
//! Gaussian splats around a center, driven by an amount from 0 (intact) to 1 (dispersed).

use super::geometry_common::{float_param, int_param, new_node, with_preview};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.points_scatter")
            .with_input("input", PortType::Geometry)
            .with_param(float_param("amount", 0.0, 0.0, 1.0))
            .with_param(float_param("distance", 1.0, -10000.0, 10000.0))
            .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(3))
            .with_param(ParamDef::new("center", ParamValue::Vec3([0.0; 3])).range(-10000.0, 10000.0))
            .with_param(ParamDef::new("axis", ParamValue::Vec3([0.0, 1.0, 0.0])).range(-1.0, 1.0))
            .with_param(float_param("turbulence", 0.2, 0.0, 10.0))
            .with_param(float_param("turbulence_scale", 1.5, 0.001, 100.0))
            .with_param(float_param("delay", 0.3, 0.0, 1.0))
            .with_param(float_param("spread", 0.5, 0.0, 1.0))
            .with_param(int_param("seed", 1, 0, 1_000_000))
            .with_param(float_param("gravity", 0.0, -10000.0, 10000.0))
            .with_param(float_param("shrink", 0.0, 0.0, 1.0))
            .with_param(float_param("fade", 0.0, 0.0, 1.0)),
    )
}

define_node!(definition);
