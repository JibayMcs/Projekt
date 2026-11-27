//! Déplacement : déplace les pixels d'une entrée selon une carte de déplacement (luminance
//! ou canaux R et G), avec une intensité et une direction.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.deplacement", "Déplacement", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_entree("carte", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(
            ParamDef::new(
                "intensite",
                "Intensité (fraction de la hauteur, -1 à 1)",
                ParamValue::Float(0.1),
            )
            .plage(-1.0, 1.0),
        )
        .avec_parametre(
            ParamDef::new("direction", "Direction (-360 à 360 degrés)", ParamValue::Float(0.0))
                .plage(-360.0, 360.0)
                .unite("°"),
        )
        .avec_parametre(
            ParamDef::new("mode", "Source du déplacement", ParamValue::Int(0)).choix(&["Luminance", "Canaux RG"]),
        )
        .avec_parametre(ParamDef::new("bord", "Bord", ParamValue::Int(2)).choix(&["Transparent", "Répéter", "Étirer"]))
}

definir_noeud!(definition);
