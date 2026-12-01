//! Lidar: point cloud laid over the depth of a texture. A scan line
//! sweeps the image and reveals the points, which stay visible then fade out.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

use super::channels_camera3d::add_camera_params;

fn definition() -> NodeKindDef {
    let def = NodeKindDef::new("texture.lidar", "Lidar", "Texture")
        .with_input("depth", PortType::Texture)
        .with_optional_input("color", PortType::Texture)
        .with_optional_input("camera", PortType::Channels)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new("grid_width", "Points en largeur (2 à 512)", ParamValue::Int(256)).range(2.0, 512.0),
        )
        .with_param(
            ParamDef::new("grid_height", "Points en hauteur (2 à 512)", ParamValue::Int(256)).range(2.0, 512.0),
        )
        .with_param(
            ParamDef::new(
                "relief",
                "Relief (fraction de la taille, -2 à 2)",
                ParamValue::Float(0.3),
            )
            .range(-2.0, 2.0),
        )
        .with_param(ParamDef::new("size", "Taille (0,01 à 10)", ParamValue::Float(2.0)).range(0.01, 10.0))
        .with_param(ParamDef::new("shape", "Forme", ParamValue::Int(0)).choices(&["Plan", "Sphère"]))
        .with_param(
            ParamDef::new(
                "point_size",
                "Taille des points (1 à 32 pixels)",
                ParamValue::Float(2.0),
            )
            .range(1.0, 32.0)
            .unit("px"),
        )
        .with_param(
            ParamDef::new(
                "sweep",
                "Vitesse du balayage (0 = sans balayage)",
                ParamValue::Float(0.5),
            )
            .range(0.0, 10.0)
            .unit("Hz"),
        )
        .with_param(
            ParamDef::new(
                "persistence",
                "Persistance des points (0 à 30 s)",
                ParamValue::Float(1.0),
            )
            .range(0.0, 30.0)
            .unit("s"),
        )
        .with_param(
            ParamDef::new(
                "noise",
                "Bruit de mesure (fraction de la taille, 0 à 0,5)",
                ParamValue::Float(0.0),
            )
            .range(0.0, 0.5),
        )
        .with_param(
            ParamDef::new("color_source", "Couleur", ParamValue::Int(0)).choices(&["Par profondeur", "Texture"]),
        )
        .with_param(ParamDef::new(
            "near",
            "Couleur des points proches",
            ParamValue::Color([0.6, 1.0, 0.8, 1.0]),
        ))
        .with_param(ParamDef::new(
            "far",
            "Couleur des points lointains",
            ParamValue::Color([0.1, 0.2, 0.6, 1.0]),
        ))
        .with_param(ParamDef::new(
            "background",
            "Couleur de fond",
            ParamValue::Color([0.0, 0.0, 0.0, 1.0]),
        ));
    add_camera_params(def)
}

define_node!(definition);
