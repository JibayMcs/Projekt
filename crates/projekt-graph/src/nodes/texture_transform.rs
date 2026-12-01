//! Texture transform: position, scale, rotation around a pivot, edge handling.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.transform", "Transformation", "Texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new("position", "Position (-1 à 1, fraction de l'image)", ParamValue::Vec2([0.0, 0.0]))
                .range(-1.0, 1.0),
        )
        .with_param(ParamDef::new("scale", "Échelle (0,01 à 10)", ParamValue::Float(1.0)).range(0.01, 10.0))
        .with_param(ParamDef::new("scale_x", "Échelle X (0,01 à 10)", ParamValue::Float(1.0)).range(0.01, 10.0))
        .with_param(ParamDef::new("scale_y", "Échelle Y (0,01 à 10)", ParamValue::Float(1.0)).range(0.01, 10.0))
        .with_param(
            ParamDef::new("rotation", "Rotation (-360 à 360 degrés)", ParamValue::Float(0.0)).range(-360.0, 360.0).unit("°"),
        )
        .with_param(
            ParamDef::new("pivot", "Pivot (0 à 1, coordonnées de l'image)", ParamValue::Vec2([0.5, 0.5])).range(0.0, 1.0),
        )
        .with_param(ParamDef::new(
            "edge",
            "Bord",
            ParamValue::Int(0),
        )
        .choices(&["Transparent", "Répéter", "Miroir", "Étirer"]))
}

define_node!(definition);
