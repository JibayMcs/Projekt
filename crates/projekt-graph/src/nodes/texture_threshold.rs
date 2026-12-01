//! Threshold: each pixel becomes the low or high color according to its luminance or a channel.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.threshold", "Seuil", "Texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("threshold", "Seuil (0 à 1)", ParamValue::Float(0.5)).range(0.0, 1.0))
        .with_param(ParamDef::new("softness", "Douceur (0 à 1)", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("low_color", "Couleur basse", ParamValue::Color([0.0, 0.0, 0.0, 1.0])))
        .with_param(ParamDef::new("high_color", "Couleur haute", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(
            ParamDef::new("channel", "Mesure", ParamValue::Int(0)).choices(&["Luminance", "Rouge", "Vert", "Bleu", "Alpha"]),
        )
}

define_node!(definition);
