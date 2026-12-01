//! Displace: moves the pixels of an input according to a displacement map (luminance
//! or R and G channels), with an intensity and a direction.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.displace", "Déplacement", "Texture")
        .with_input("input", PortType::Texture)
        .with_input("map", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new(
                "intensity",
                "Intensité (fraction de la hauteur, -1 à 1)",
                ParamValue::Float(0.1),
            )
            .range(-1.0, 1.0),
        )
        .with_param(
            ParamDef::new("direction", "Direction (-360 à 360 degrés)", ParamValue::Float(0.0))
                .range(-360.0, 360.0)
                .unit("°"),
        )
        .with_param(
            ParamDef::new("mode", "Source du déplacement", ParamValue::Int(0)).choices(&["Luminance", "Canaux RG"]),
        )
        .with_param(ParamDef::new("edge", "Bord", ParamValue::Int(2)).choices(&["Transparent", "Répéter", "Étirer"]))
}

define_node!(definition);
