//! Instances: copies a geometry onto a grid, a circle, a sphere, random positions
//! or orbits (planets, pendulums). The mesh stays shared: only the
//! matrices and colors of the instances are computed.

use super::geometry_common::{with_preview, int_param, float_param, new_node};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.instances")
            .with_input("input", PortType::Geometry)
            .with_param(
                ParamDef::new("layout", ParamValue::Int(0))
                    .choices(5),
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
            ),
    )
}

define_node!(definition);
