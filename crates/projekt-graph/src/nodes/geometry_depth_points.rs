//! Point cloud of a depth texture.

use super::geometry_common::{float_param, int_param, new_node, with_preview};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.depth_points")
            .with_input("depth", PortType::Texture)
            .with_optional_input("color", PortType::Texture)
            // Channels of the depth camera: they replace near, far, invert and fov.
            .with_optional_input("optics", PortType::Channels)
            .with_param(int_param("step", 2, 1, 64))
            // Points farther than this are dropped (0: none).
            .with_param(float_param("threshold", 0.0, 0.0, 65.0).unit("m"))
            .with_param(int_param("max_points", 100_000, 1000, 500_000))
            .with_param(float_param("near", 0.5, 0.0, 20.0).unit("m"))
            .with_param(float_param("far", 4.0, 0.1, 65.0).unit("m"))
            .with_param(ParamDef::new("invert", ParamValue::Bool(false)))
            .with_param(float_param("fov", 46.8, 1.0, 170.0).unit("°"))
            // Distance from the camera that lands on the origin of the scene.
            .with_param(float_param("pivot", 2.0, 0.0, 65.0).unit("m")),
    )
}

define_node!(definition);
