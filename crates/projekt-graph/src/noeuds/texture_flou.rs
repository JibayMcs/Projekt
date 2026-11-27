//! Flou gaussien séparable (deux passes), ou directionnel (une passe).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.flou", "Flou", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("rayon", "Rayon", ParamValue::Float(8.0)).plage(0.0, 256.0).unite("px"))
        .avec_parametre(
            ParamDef::new("qualite", "Qualité", ParamValue::Int(1)).choix(&["Basse", "Moyenne", "Haute", "Très haute"]),
        )
        .avec_parametre(ParamDef::new("directionnel", "Directionnel", ParamValue::Bool(false)))
        .avec_parametre(ParamDef::new("angle", "Angle", ParamValue::Float(0.0)).plage(-360.0, 360.0).unite("°"))
}

definir_noeud!(definition);
