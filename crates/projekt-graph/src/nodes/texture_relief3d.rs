//! Relief 3D: vertex grid displaced in depth by the luminance of a texture,
//! textured by another input (or by the same one), rendered as surface, wireframe or points.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

use super::channels_camera3d::add_camera_params;

fn definition() -> NodeKindDef {
    let def = NodeKindDef::new("texture.relief3d", "Relief 3D", "Texture")
        .with_input("depth", PortType::Texture)
        .with_optional_input("color", PortType::Texture)
        .with_optional_input("camera", PortType::Channels)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new("grid_width", "Sommets en largeur (2 à 512)", ParamValue::Int(256)).range(2.0, 512.0),
        )
        .with_param(
            ParamDef::new("grid_height", "Sommets en hauteur (2 à 512)", ParamValue::Int(256)).range(2.0, 512.0),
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
        .with_param(ParamDef::new("mode", "Rendu", ParamValue::Int(0)).choices(&["Surface", "Fil de fer", "Points"]))
        .with_param(
            ParamDef::new(
                "point_size",
                "Taille des points (1 à 32 pixels)",
                ParamValue::Float(2.0),
            )
            .range(1.0, 32.0)
            .unit("px"),
        )
        .with_param(ParamDef::new(
            "background",
            "Couleur de fond",
            ParamValue::Color([0.0, 0.0, 0.0, 1.0]),
        ));
    add_camera_params(def)
}

define_node!(definition);
