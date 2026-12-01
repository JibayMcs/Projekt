//! Color map: gradient of 2 to 5 colors over the luminance, animated offset and posterization.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.color_map", "Carte de couleurs", "Texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("count", "Nombre de couleurs (2 à 5)", ParamValue::Int(3)).range(2.0, 5.0))
        .with_param(ParamDef::new("color_1", "Couleur 1", ParamValue::Color([0.0, 0.0, 0.0, 1.0])))
        .with_param(ParamDef::new("color_2", "Couleur 2", ParamValue::Color([0.5, 0.1, 0.6, 1.0])))
        .with_param(ParamDef::new("color_3", "Couleur 3", ParamValue::Color([1.0, 0.5, 0.1, 1.0])))
        .with_param(ParamDef::new("color_4", "Couleur 4", ParamValue::Color([1.0, 0.95, 0.6, 1.0])))
        .with_param(ParamDef::new("color_5", "Couleur 5", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(ParamDef::new("offset", "Décalage (0 à 1)", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(
            ParamDef::new("speed", "Vitesse de défilement (tours par seconde)", ParamValue::Float(0.0)).range(-2.0, 2.0),
        )
        .with_param(
            ParamDef::new("posterize", "Postérisation (niveaux, 0 = désactivée)", ParamValue::Int(0)).range(0.0, 32.0),
        )
}

define_node!(definition);
