//! Décalage chromatique : aberration radiale (depuis le centre) ou directionnelle (selon un angle).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.decalage_chromatique", "Décalage chromatique", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("intensite", "Intensité (fraction de l'image)", ParamValue::Float(0.01)).plage(0.0, 0.2))
        .avec_parametre(
            ParamDef::new("mode", "Mode", ParamValue::Int(0)).choix(&["Radiale", "Directionnelle"]),
        )
        .avec_parametre(
            ParamDef::new("angle", "Angle (directionnelle, degrés)", ParamValue::Float(0.0)).plage(-180.0, 180.0).unite("°"),
        )
}

definir_noeud!(definition);
