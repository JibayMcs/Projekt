//! Decimation of the points of a point cloud, of a mesh (its vertices) or of Gaussian splats:
//! one out of N, a target number or a proportion, regularly or at random.

use super::geometry_common::{float_param, int_param, new_node, with_preview};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.points_decimate")
            .with_input("input", PortType::Geometry)
            .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(3))
            .with_param(float_param("value", 2.0, 0.0, 16_000_000.0))
            .with_param(ParamDef::new("random", ParamValue::Bool(false)))
            .with_param(int_param("seed", 1, 0, 1_000_000)),
    )
}

define_node!(definition);
