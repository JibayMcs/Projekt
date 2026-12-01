//! Chroma key: makes the pixels close to a key color transparent.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.chroma_key", "Incrustation couleur", "Texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("color", "Couleur clé", ParamValue::Color([0.0, 1.0, 0.0, 1.0])))
        .with_param(ParamDef::new("tolerance", "Tolérance (0 à 1)", ParamValue::Float(0.2)).range(0.0, 1.0))
        .with_param(ParamDef::new("softness", "Douceur (0 à 1)", ParamValue::Float(0.1)).range(0.0, 1.0))
        .with_param(
            ParamDef::new("spill", "Suppression du débordement (0 à 1)", ParamValue::Float(0.5)).range(0.0, 1.0),
        )
        .with_param(ParamDef::new("invert", "Inverser la sélection", ParamValue::Bool(false)))
        .with_param(
            ParamDef::new("output_mode", "Sortie", ParamValue::Int(0)).choices(&["Image avec alpha", "Masque"]),
        )
}

define_node!(definition);
