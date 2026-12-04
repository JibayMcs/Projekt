//! Coloring of the points of a point cloud, of a mesh (its vertex colors) or of Gaussian splats:
//! gradient by height, distance or position along an axis, solid color, or planar projection of
//! a texture.

use super::geometry_common::{float_param, int_param, new_node, with_preview};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn color(id: &str, rgba: [f32; 4]) -> ParamDef {
    ParamDef::new(id, ParamValue::Color(rgba))
}

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.points_color")
            .with_input("input", PortType::Geometry)
            .with_optional_input("texture", PortType::Texture)
            .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(5))
            // Gradient stops, sorted by position: the third and fourth fall between the first two.
            .with_param(int_param("count", 3, 2, 4))
            .with_param(color("color_1", [0.0, 0.1, 1.0, 1.0]))
            .with_param(float_param("position_1", 0.0, 0.0, 1.0))
            .with_param(color("color_2", [1.0, 0.05, 0.0, 1.0]))
            .with_param(float_param("position_2", 1.0, 0.0, 1.0))
            .with_param(color("color_3", [0.0, 1.0, 0.2, 1.0]))
            .with_param(float_param("position_3", 0.5, 0.0, 1.0))
            .with_param(color("color_4", [1.0, 0.8, 0.0, 1.0]))
            .with_param(float_param("position_4", 0.75, 0.0, 1.0))
            .with_param(color("color", [1.0, 1.0, 1.0, 1.0]))
            .with_param(ParamDef::new("point", ParamValue::Vec3([0.0; 3])).range(-10000.0, 10000.0))
            .with_param(ParamDef::new("direction", ParamValue::Vec3([1.0, 0.0, 0.0])).range(-1.0, 1.0))
            .with_param(ParamDef::new("projection_axis", ParamValue::Int(2)).choices(3))
            .with_param(ParamDef::new("auto_range", ParamValue::Bool(true)))
            .with_param(float_param("range_min", 0.0, -10000.0, 10000.0))
            .with_param(float_param("range_max", 1.0, -10000.0, 10000.0))
            .with_param(ParamDef::new("blend", ParamValue::Int(0)).choices(3))
            .with_param(float_param("mix", 1.0, 0.0, 1.0))
            .with_param(float_param("alpha", 1.0, 0.0, 1.0))
            .with_param(ParamDef::new("clear_view_dependent", ParamValue::Bool(true))),
    )
}

define_node!(definition);
