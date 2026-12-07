//! Instances: copies a geometry onto a grid, a circle, a sphere, random positions
//! or orbits (planets, pendulums). The mesh stays shared: only the
//! matrices, colors, time offsets and free values of the instances are computed. The
//! "Points" layout puts one copy on each point of the `points` input; the `times` and `values`
//! inputs feed one channel per copy.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.instances")
            .with_input("input", PortType::Geometry)
            .with_optional_input("points", PortType::Geometry)
            .with_optional_input("times", PortType::Channels)
            .with_optional_input("values", PortType::Channels)
            .with_param(
                ParamDef::new("layout", ParamValue::Int(0))
                    .choices(6),
            )
            .with_param(int_param("count", 12, 1, 100_000))
            .with_param(int_param("grid_x", 4, 1, 200))
            .with_param(int_param("grid_y", 1, 1, 200))
            .with_param(int_param("grid_z", 4, 1, 200))
            .with_param(float_param("spacing", 2.0, 0.0, 1000.0))
            .with_param(float_param("radius", 3.0, 0.0, 10000.0))
            .with_param(int_param("seed", 1, 0, 1_000_000))
            .with_param(float_param("scale", 1.0, 0.0, 1000.0))
            .with_param(float_param("scale_variation", 0.0, 0.0, 1.0))
            .with_param(
                ParamDef::new("orientation", ParamValue::Bool(false)),
            )
            .with_param(ParamDef::new("color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
            .with_param(ParamDef::new("end_color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
            .with_param(
                ParamDef::new("motion", ParamValue::Int(0)).choices(2),
            )
            .with_param(float_param("radius_step", 1.0, 0.0, 10000.0))
            .with_param(
                float_param("speed", 30.0, -3600.0, 3600.0)
                    .unit("°/s"),
            )
            .with_param(float_param("speed_law", 1.5, 0.0, 4.0))
            .with_param(
                float_param("tilt", 0.0, 0.0, 180.0).unit("°"),
            )
            .with_param(
                float_param("amplitude", 45.0, 0.0, 180.0).unit("°"),
            )
            .with_param(float_param("time_step", 0.0, -3600.0, 3600.0).unit("s"))
            .with_param(float_param("value", 0.0, -1_000_000.0, 1_000_000.0))
            .with_param(ParamDef::new("point_value", ParamValue::Int(0)).choices(7))
            .with_param(ParamDef::new("point_time", ParamValue::Int(0)).choices(7))
            .with_param(ParamDef::new("point_color", ParamValue::Bool(true)))
            .with_param(ParamDef::new("point_normal", ParamValue::Bool(false))),
    )
}

define_node!(definition);
