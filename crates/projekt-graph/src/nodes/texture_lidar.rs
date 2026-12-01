//! Lidar: point cloud laid over the depth of a texture. A scan line
//! sweeps the image and reveals the points, which stay visible then fade out.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

use super::channels_camera3d::add_camera_params;

fn definition() -> NodeKindDef {
    let def = NodeKindDef::new("texture.lidar", "texture")
        .with_input("depth", PortType::Texture)
        .with_optional_input("color", PortType::Texture)
        .with_optional_input("camera", PortType::Channels)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new("grid_width", ParamValue::Int(256)).range(2.0, 512.0),
        )
        .with_param(
            ParamDef::new("grid_height", ParamValue::Int(256)).range(2.0, 512.0),
        )
        .with_param(
            ParamDef::new(
                "relief",
                ParamValue::Float(0.3),
            )
            .range(-2.0, 2.0),
        )
        .with_param(ParamDef::new("size", ParamValue::Float(2.0)).range(0.01, 10.0))
        .with_param(ParamDef::new("shape", ParamValue::Int(0)).choices(2))
        .with_param(
            ParamDef::new(
                "point_size",
                ParamValue::Float(2.0),
            )
            .range(1.0, 32.0)
            .unit("px"),
        )
        .with_param(
            ParamDef::new(
                "sweep",
                ParamValue::Float(0.5),
            )
            .range(0.0, 10.0)
            .unit("Hz"),
        )
        .with_param(
            ParamDef::new(
                "persistence",
                ParamValue::Float(1.0),
            )
            .range(0.0, 30.0)
            .unit("s"),
        )
        .with_param(
            ParamDef::new(
                "noise",
                ParamValue::Float(0.0),
            )
            .range(0.0, 0.5),
        )
        .with_param(
            ParamDef::new("color_source", ParamValue::Int(0)).choices(2),
        )
        .with_param(ParamDef::new(
            "near",
            ParamValue::Color([0.6, 1.0, 0.8, 1.0]),
        ))
        .with_param(ParamDef::new(
            "far",
            ParamValue::Color([0.1, 0.2, 0.6, 1.0]),
        ))
        .with_param(ParamDef::new(
            "background",
            ParamValue::Color([0.0, 0.0, 0.0, 1.0]),
        ));
    add_camera_params(def)
}

define_node!(definition);
