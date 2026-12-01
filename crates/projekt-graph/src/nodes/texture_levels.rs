//! Color adjustments of a texture: input levels, gamma, brightness, contrast,
//! saturation, hue, inversion and opacity.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.levels", "Niveaux", "Texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("brightness", "Luminosité (-1 à 1)", ParamValue::Float(0.0)).range(-1.0, 1.0))
        .with_param(ParamDef::new("contrast", "Contraste (-1 à 1)", ParamValue::Float(0.0)).range(-1.0, 1.0))
        .with_param(ParamDef::new("gamma", "Gamma (0,1 à 10)", ParamValue::Float(1.0)).range(0.1, 10.0))
        .with_param(ParamDef::new("saturation", "Saturation (0 à 2)", ParamValue::Float(1.0)).range(0.0, 2.0))
        .with_param(
            ParamDef::new("hue", "Teinte (-180 à 180 degrés)", ParamValue::Float(0.0)).range(-180.0, 180.0).unit("°"),
        )
        .with_param(ParamDef::new("invert", "Inversion", ParamValue::Bool(false)))
        .with_param(ParamDef::new("opacity", "Opacité (0 à 1)", ParamValue::Float(1.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("black", "Noir d'entrée (0 à 1)", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("white", "Blanc d'entrée (0 à 1)", ParamValue::Float(1.0)).range(0.0, 1.0))
}

define_node!(definition);
