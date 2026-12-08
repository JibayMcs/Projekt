//! Material: dresses a geometry (color, color texture, emission, roughness,
//! vertex displacement by a texture, optional WGSL shader) for the Render 3D node.

use super::geometry_common::{OUTPUT, float_param};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("geometry.material", "geometry")
        .with_input("geometry", PortType::Geometry)
        .with_optional_input("color", PortType::Texture)
        .with_optional_input("emission", PortType::Texture)
        .with_optional_input("displacement", PortType::Texture)
        .with_optional_input("tex1", PortType::Texture)
        .with_optional_input("tex2", PortType::Texture)
        .with_optional_input("tex3", PortType::Texture)
        .with_optional_input("tex4", PortType::Texture)
        .with_output(OUTPUT, PortType::Geometry)
        .with_param(ParamDef::new("color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(ParamDef::new("emission_color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(float_param("emission_intensity", 0.0, 0.0, 100.0))
        .with_param(float_param("roughness", 0.5, 0.0, 1.0))
        // 0: dielectric (plastic, stone...), 1: metal (no diffuse part, tinted reflections).
        .with_param(float_param("metallic", 0.0, 0.0, 1.0))
        .with_param(float_param("displacement", 0.0, -100.0, 100.0))
        .with_param(ParamDef::new(
            "shader",
            ParamValue::Text(String::new()),
        ))
        // Render modes (0: surface, the default; 1: wireframe; 2: points).
        .with_param(ParamDef::new("render_mode", ParamValue::Int(0)).choices(3))
        .with_param(ParamDef::new("wire_width", ParamValue::Float(1.0)).range(0.5, 16.0).unit("px"))
        .with_param(ParamDef::new("wire_color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(ParamDef::new("wire_edges_only", ParamValue::Bool(true)))
        .with_param(ParamDef::new("point_size", ParamValue::Float(4.0)).range(1.0, 256.0).unit("px"))
        .with_param(ParamDef::new("point_round", ParamValue::Bool(true)))
        .with_param(ParamDef::new("point_attenuation", ParamValue::Float(0.0)).range(0.0, 10.0))
        // Shadows of the lights that cast them (see `geometry.light`).
        .with_param(ParamDef::new("cast_shadows", ParamValue::Bool(true)))
        .with_param(ParamDef::new("receive_shadows", ParamValue::Bool(true)))
}

define_node!(definition);
