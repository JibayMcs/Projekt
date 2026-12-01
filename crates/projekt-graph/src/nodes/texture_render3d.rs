//! Render 3D: several objects (geometry, with a material if needed), lights and a
//! camera, rendered with depth, fog, glow of emissive objects and MSAA.

use super::channels_camera3d::add_camera_params;
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Number of object and light inputs of the node.
const MAX_OBJECTS: usize = 16;
const MAX_LIGHTS: usize = 4;

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("texture.render3d", "texture");
    for i in 1..=MAX_OBJECTS {
        def = def.with_optional_input(&format!("object{i}"), PortType::Geometry);
    }
    for i in 1..=MAX_LIGHTS {
        def = def.with_optional_input(&format!("light{i}"), PortType::Geometry);
    }
    def = def
        .with_optional_input("camera", PortType::Channels)
        .with_optional_input("environment", PortType::Texture)
        .with_output("output", PortType::Texture)
        // Linear depth normalized between `near` (0) and `far` (1), in the R, G and B channels.
        .with_output("depth", PortType::Texture)
        .with_param(ParamDef::new("depth", ParamValue::Bool(true)))
        .with_param(ParamDef::new("near", ParamValue::Float(0.05)).range(0.0001, 100.0))
        .with_param(ParamDef::new("far", ParamValue::Float(200.0)).range(1.0, 100000.0))
        .with_param(ParamDef::new("background", ParamValue::Color([0.02, 0.02, 0.04, 1.0])))
        .with_param(
            ParamDef::new("environment_intensity", ParamValue::Float(1.0)).range(0.0, 20.0),
        )
        .with_param(ParamDef::new("fog", ParamValue::Float(0.0)).range(0.0, 5.0))
        .with_param(ParamDef::new("fog_color", ParamValue::Color([0.05, 0.06, 0.09, 1.0])))
        .with_param(ParamDef::new("halo", ParamValue::Float(0.6)).range(0.0, 10.0))
        .with_param(
            ParamDef::new("halo_radius", ParamValue::Float(16.0)).range(1.0, 200.0).unit("px"),
        )
        .with_param(ParamDef::new("msaa", ParamValue::Int(1)).choices(2))
        .with_param(ParamDef::new(
            "default_lighting",
            ParamValue::Bool(true),
        ));
    add_camera_params(def)
}

define_node!(definition);
