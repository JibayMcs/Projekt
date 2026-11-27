//! Seuil : chaque pixel passe à la couleur basse ou haute selon sa luminance ou un canal.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.seuil", "Seuil", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("seuil", "Seuil (0 à 1)", ParamValue::Float(0.5)).plage(0.0, 1.0))
        .avec_parametre(ParamDef::new("douceur", "Douceur (0 à 1)", ParamValue::Float(0.0)).plage(0.0, 1.0))
        .avec_parametre(ParamDef::new("couleur_basse", "Couleur basse", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0])))
        .avec_parametre(ParamDef::new("couleur_haute", "Couleur haute", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0])))
        .avec_parametre(
            ParamDef::new("canal", "Mesure", ParamValue::Int(0)).choix(&["Luminance", "Rouge", "Vert", "Bleu", "Alpha"]),
        )
}

definir_noeud!(definition);
