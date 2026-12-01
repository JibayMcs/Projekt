//! Playback of a video file (hardware decoding if possible, on a dedicated thread).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.video", "texture")
        .with_output("output", PortType::Texture)
        // Only rendered with motion vectors enabled: RG16Float, displacement in pixels of the
        // video per block (x, y), grid of 8-pixel cells spread over the image.
        .with_output("motion", PortType::Texture)
        .with_param(ParamDef::new("file", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("playing", ParamValue::Bool(true)))
        .with_param(ParamDef::new("loop", ParamValue::Bool(true)))
        .with_param(ParamDef::new("speed", ParamValue::Float(1.0)).range(0.0, 8.0))
        .with_param(
            ParamDef::new("offset", ParamValue::Float(0.0)).range(-3600.0, 3600.0).unit("s"),
        )
        .with_param(
            ParamDef::new("time_mode", ParamValue::Int(0)).choices(2),
        )
        .with_param(
            ParamDef::new("fit", ParamValue::Int(0)).choices(3),
        )
        .with_param(
            ParamDef::new("acceleration", ParamValue::Int(0))
                .choices(5),
        )
        .with_param(ParamDef::new(
            "motion_vectors",
            ParamValue::Bool(false),
        ))
}

define_node!(definition);
