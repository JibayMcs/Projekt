//! Deformation of a geometry: noise (along the normal or free), twist and bend around an axis,
//! inflation. The vertices move, the normals are recomputed; the instances are kept.

use super::geometry_common::{float_param, int_param, new_node, with_preview};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.deform")
            .with_input("input", PortType::Geometry)
            .with_param(float_param("noise_amplitude", 0.0, 0.0, 100.0))
            .with_param(float_param("noise_scale", 1.0, 0.001, 100.0))
            .with_param(float_param("noise_speed", 0.0, -100.0, 100.0))
            .with_param(int_param("noise_seed", 0, 0, 100_000))
            .with_param(ParamDef::new("noise_mode", ParamValue::Int(0)).choices(2))
            .with_param(float_param("twist_angle", 0.0, -3600.0, 3600.0).unit("°/u"))
            .with_param(ParamDef::new("twist_axis", ParamValue::Int(1)).choices(3))
            .with_param(float_param("bend_angle", 0.0, -3600.0, 3600.0).unit("°/u"))
            .with_param(ParamDef::new("bend_axis", ParamValue::Int(1)).choices(3))
            .with_param(float_param("inflate", 0.0, -100.0, 100.0)),
    )
}

define_node!(definition);
