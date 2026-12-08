//! Projection: converts an image between the perspective, equirectangular, fisheye and cubemap
//! cross projections (360 videos, domes, VR).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    // Choices of `source` and `projection`: 0 perspective, 1 equirectangular, 2 fisheye,
    // 3 cubemap cross (the same as the `projection` of `texture.render3d`).
    let angle = |id: &str| ParamDef::new(id, ParamValue::Float(180.0)).range(180.0, 360.0).unit("°");
    let fov = |id: &str| ParamDef::new(id, ParamValue::Float(60.0)).range(5.0, 170.0).unit("°");
    let turn = |id: &str, limit: f32| ParamDef::new(id, ParamValue::Float(0.0)).range(-limit, limit).unit("°");
    NodeKindDef::new("texture.projection", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("source", ParamValue::Int(1)).choices(4))
        .with_param(angle("source_angle"))
        .with_param(fov("source_fov"))
        .with_param(ParamDef::new("projection", ParamValue::Int(2)).choices(4))
        .with_param(angle("fisheye_angle"))
        .with_param(fov("fov"))
        // Orientation of the output view inside the source.
        .with_param(turn("yaw", 180.0))
        .with_param(turn("pitch", 180.0))
        .with_param(turn("roll", 180.0))
}

define_node!(definition);
