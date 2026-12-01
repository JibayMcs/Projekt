//! Light: ambient, directional (sun) or point, with color and intensity.
//! Its output links to a `light` input of the Render 3D node.

use super::geometry_common::{OUTPUT, float_param};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("geometry.light", "geometry")
        .with_output(OUTPUT, PortType::Geometry)
        .with_param(ParamDef::new("type", ParamValue::Int(1)).choices(3))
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
}

define_node!(definition);
