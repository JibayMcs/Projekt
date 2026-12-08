//! Light: ambient, directional (sun), point or spot, with color and intensity, and an optional
//! shadow map (directional and spot lights). Its output links to a `light` input of the Render 3D
//! node.

use super::geometry_common::{OUTPUT, float_param};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("geometry.light", "geometry")
        .with_output(OUTPUT, PortType::Geometry)
        // 0: ambient, 1: directional, 2: point, 3: spot.
        .with_param(ParamDef::new("type", ParamValue::Int(1)).choices(4))
        .with_param(ParamDef::new("color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(float_param("intensity", 1.0, 0.0, 1000.0))
        .with_param(
            ParamDef::new("direction", ParamValue::Vec3([-0.4, -0.7, -0.6]))
                .range(-1000.0, 1000.0),
        )
        .with_param(
            ParamDef::new("position", ParamValue::Vec3([3.0, 3.0, 3.0])).range(-10000.0, 10000.0),
        )
        .with_param(float_param("range", 10.0, 0.01, 10000.0))
        .with_param(ParamDef::new("spot_angle", ParamValue::Float(30.0)).range(1.0, 89.0).unit("°"))
        .with_param(float_param("spot_blend", 0.2, 0.0, 1.0))
        // Shadow map, off by default: the projects made before the shadows render as they did.
        .with_param(ParamDef::new("cast_shadows", ParamValue::Bool(false)))
        // 0: 512, 1: 1024, 2: 2048, 3: 4096 texels.
        .with_param(ParamDef::new("shadow_resolution", ParamValue::Int(1)).choices(4))
        .with_param(ParamDef::new("shadow_softness", ParamValue::Float(1.0)).range(0.0, 8.0).unit("px"))
        .with_param(float_param("shadow_bias", 1.5, 0.0, 20.0))
}

define_node!(definition);
