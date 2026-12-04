//! Crop of the points of a point cloud, of a mesh (its vertices) or of Gaussian splats by a box,
//! a sphere, a vertical cylinder or a half-space, with an optional soft edge.

use super::geometry_common::{float_param, new_node, with_preview};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.points_crop")
            .with_input("input", PortType::Geometry)
            .with_param(ParamDef::new("shape", ParamValue::Int(0)).choices(4))
            .with_param(ParamDef::new("center", ParamValue::Vec3([0.0; 3])).range(-10000.0, 10000.0))
            .with_param(ParamDef::new("size", ParamValue::Vec3([1.0; 3])).range(0.0, 10000.0))
            .with_param(float_param("radius", 0.5, 0.0, 10000.0))
            .with_param(ParamDef::new("rotation", ParamValue::Vec3([0.0; 3])).range(-3600.0, 3600.0).unit("°"))
            .with_param(ParamDef::new("normal", ParamValue::Vec3([0.0, 1.0, 0.0])).range(-1.0, 1.0))
            .with_param(ParamDef::new("invert", ParamValue::Bool(false)))
            .with_param(ParamDef::new("soft", ParamValue::Bool(false)))
            .with_param(float_param("fade_width", 0.1, 0.0, 10000.0)),
    )
}

define_node!(definition);
