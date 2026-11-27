//! Transformation d'une texture : position, échelle, rotation autour d'un pivot, gestion des bords.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.transformation", "Transformation", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(
            ParamDef::new("position", "Position (-1 à 1, fraction de l'image)", ParamValue::Vec2([0.0, 0.0]))
                .plage(-1.0, 1.0),
        )
        .avec_parametre(ParamDef::new("echelle", "Échelle (0,01 à 10)", ParamValue::Float(1.0)).plage(0.01, 10.0))
        .avec_parametre(ParamDef::new("echelle_x", "Échelle X (0,01 à 10)", ParamValue::Float(1.0)).plage(0.01, 10.0))
        .avec_parametre(ParamDef::new("echelle_y", "Échelle Y (0,01 à 10)", ParamValue::Float(1.0)).plage(0.01, 10.0))
        .avec_parametre(
            ParamDef::new("rotation", "Rotation (-360 à 360 degrés)", ParamValue::Float(0.0)).plage(-360.0, 360.0).unite("°"),
        )
        .avec_parametre(
            ParamDef::new("pivot", "Pivot (0 à 1, coordonnées de l'image)", ParamValue::Vec2([0.5, 0.5])).plage(0.0, 1.0),
        )
        .avec_parametre(ParamDef::new(
            "bord",
            "Bord",
            ParamValue::Int(0),
        )
        .choix(&["Transparent", "Répéter", "Miroir", "Étirer"]))
}

definir_noeud!(definition);
