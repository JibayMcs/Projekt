//! Gradient between two colors: linear, radial or angular.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.gradient", "Dégradé", "Texture")
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("shape", "Forme", ParamValue::Int(0)).choices(&["Linéaire", "Radial", "Angulaire"]))
        .with_param(ParamDef::new("color_a", "Couleur A", ParamValue::Color([0.0, 0.0, 0.0, 1.0])))
        .with_param(ParamDef::new("color_b", "Couleur B", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(
            ParamDef::new("midpoint", "Position du milieu (0 à 1)", ParamValue::Float(0.5)).range(0.0, 1.0),
        )
        .with_param(
            ParamDef::new("angle", "Angle (-360 à 360 degrés)", ParamValue::Float(0.0)).range(-360.0, 360.0).unit("°"),
        )
        .with_param(ParamDef::new("center", "Centre (0 à 1)", ParamValue::Vec2([0.5, 0.5])).range(0.0, 1.0))
        .with_param(ParamDef::new("repeat", "Répétitions (1 à 64)", ParamValue::Int(1)).range(1.0, 64.0))
}

define_node!(definition);
