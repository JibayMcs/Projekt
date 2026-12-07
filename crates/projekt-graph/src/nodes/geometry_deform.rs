//! Deformation of a geometry. Mode 0: noise (along the normal or free), twist and bend around an
//! axis, inflation; the vertices move, the normals are recomputed, the instances are kept. Mode 1:
//! a wave (radial rings or a plane sine), applied on the GPU to the points.

use super::geometry_common::{float_param, int_param, new_node, with_preview};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.deform")
            .with_input("input", PortType::Geometry)
            .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(2))
            .with_param(float_param("noise_amplitude", 0.0, 0.0, 100.0))
            .with_param(float_param("noise_scale", 1.0, 0.001, 100.0))
            .with_param(float_param("noise_speed", 0.0, -100.0, 100.0))
            .with_param(int_param("noise_seed", 0, 0, 100_000))
            .with_param(ParamDef::new("noise_mode", ParamValue::Int(0)).choices(2))
            .with_param(float_param("twist_angle", 0.0, -3600.0, 3600.0).unit("°/u"))
            .with_param(ParamDef::new("twist_axis", ParamValue::Int(1)).choices(3))
            .with_param(float_param("bend_angle", 0.0, -3600.0, 3600.0).unit("°/u"))
            .with_param(ParamDef::new("bend_axis", ParamValue::Int(1)).choices(3))
            .with_param(float_param("inflate", 0.0, -100.0, 100.0))
            .with_param(ParamDef::new("wave_shape", ParamValue::Int(0)).choices(2))
            .with_param(ParamDef::new("center", ParamValue::Vec3([0.0; 3])).range(-10000.0, 10000.0))
            .with_param(ParamDef::new("axis", ParamValue::Vec3([0.0, 1.0, 0.0])).range(-1.0, 1.0))
            .with_param(ParamDef::new("direction", ParamValue::Vec3([0.0; 3])).range(-1.0, 1.0))
            .with_param(float_param("wavelength", 1.0, 0.001, 10000.0))
            .with_param(float_param("phase", 0.0, -3600.0, 3600.0).unit("°"))
            .with_param(float_param("speed", 1.0, -10000.0, 10000.0))
            .with_param(float_param("amplitude", 0.2, 0.0, 10000.0))
            .with_param(float_param("attenuation", 0.0, 0.0, 100.0))
            .with_param(ParamDef::new("impulse", ParamValue::Bool(false)))
            .with_param(float_param("ring_width", 1.0, 0.001, 10000.0)),
    )
}

define_node!(definition);
