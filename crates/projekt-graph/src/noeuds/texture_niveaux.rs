//! Réglages de couleur d'une texture : niveaux d'entrée, gamma, luminosité, contraste,
//! saturation, teinte, inversion et opacité.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.niveaux", "Niveaux", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("luminosite", "Luminosité (-1 à 1)", ParamValue::Float(0.0)).plage(-1.0, 1.0))
        .avec_parametre(ParamDef::new("contraste", "Contraste (-1 à 1)", ParamValue::Float(0.0)).plage(-1.0, 1.0))
        .avec_parametre(ParamDef::new("gamma", "Gamma (0,1 à 10)", ParamValue::Float(1.0)).plage(0.1, 10.0))
        .avec_parametre(ParamDef::new("saturation", "Saturation (0 à 2)", ParamValue::Float(1.0)).plage(0.0, 2.0))
        .avec_parametre(
            ParamDef::new("teinte", "Teinte (-180 à 180 degrés)", ParamValue::Float(0.0)).plage(-180.0, 180.0).unite("°"),
        )
        .avec_parametre(ParamDef::new("inversion", "Inversion", ParamValue::Bool(false)))
        .avec_parametre(ParamDef::new("opacite", "Opacité (0 à 1)", ParamValue::Float(1.0)).plage(0.0, 1.0))
        .avec_parametre(ParamDef::new("noir", "Noir d'entrée (0 à 1)", ParamValue::Float(0.0)).plage(0.0, 1.0))
        .avec_parametre(ParamDef::new("blanc", "Blanc d'entrée (0 à 1)", ParamValue::Float(1.0)).plage(0.0, 1.0))
}

definir_noeud!(definition);
