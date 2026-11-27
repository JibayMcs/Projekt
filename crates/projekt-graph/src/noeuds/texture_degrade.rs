//! Dégradé entre deux couleurs : linéaire, radial ou angulaire.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.degrade", "Dégradé", "Texture")
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("forme", "Forme", ParamValue::Int(0)).choix(&["Linéaire", "Radial", "Angulaire"]))
        .avec_parametre(ParamDef::new("couleur_a", "Couleur A", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0])))
        .avec_parametre(ParamDef::new("couleur_b", "Couleur B", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0])))
        .avec_parametre(
            ParamDef::new("milieu", "Position du milieu (0 à 1)", ParamValue::Float(0.5)).plage(0.0, 1.0),
        )
        .avec_parametre(
            ParamDef::new("angle", "Angle (-360 à 360 degrés)", ParamValue::Float(0.0)).plage(-360.0, 360.0).unite("°"),
        )
        .avec_parametre(ParamDef::new("centre", "Centre (0 à 1)", ParamValue::Vec2([0.5, 0.5])).plage(0.0, 1.0))
        .avec_parametre(ParamDef::new("repetition", "Répétitions (1 à 64)", ParamValue::Int(1)).plage(1.0, 64.0))
}

definir_noeud!(definition);
