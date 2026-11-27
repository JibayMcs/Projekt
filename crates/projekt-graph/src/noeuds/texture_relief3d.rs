//! Relief 3D : grille de sommets déplacée en profondeur par la luminance d'une texture,
//! texturée par une autre entrée (ou par la même), rendue en surface, fil de fer ou points.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

use super::canaux_camera3d::ajouter_parametres_camera;

fn definition() -> NodeKindDef {
    let def = NodeKindDef::new("texture.relief3d", "Relief 3D", "Texture")
        .avec_entree("profondeur", PortType::Texture)
        .avec_entree_optionnelle("couleur", PortType::Texture)
        .avec_entree_optionnelle("camera", PortType::Canaux)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(
            ParamDef::new("grille_largeur", "Sommets en largeur (2 à 512)", ParamValue::Int(256)).plage(2.0, 512.0),
        )
        .avec_parametre(
            ParamDef::new("grille_hauteur", "Sommets en hauteur (2 à 512)", ParamValue::Int(256)).plage(2.0, 512.0),
        )
        .avec_parametre(
            ParamDef::new(
                "relief",
                "Relief (fraction de la taille, -2 à 2)",
                ParamValue::Float(0.3),
            )
            .plage(-2.0, 2.0),
        )
        .avec_parametre(ParamDef::new("taille", "Taille (0,01 à 10)", ParamValue::Float(2.0)).plage(0.01, 10.0))
        .avec_parametre(ParamDef::new("forme", "Forme", ParamValue::Int(0)).choix(&["Plan", "Sphère"]))
        .avec_parametre(ParamDef::new("mode", "Rendu", ParamValue::Int(0)).choix(&["Surface", "Fil de fer", "Points"]))
        .avec_parametre(
            ParamDef::new(
                "taille_point",
                "Taille des points (1 à 32 pixels)",
                ParamValue::Float(2.0),
            )
            .plage(1.0, 32.0)
            .unite("px"),
        )
        .avec_parametre(ParamDef::new(
            "fond",
            "Couleur de fond",
            ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]),
        ));
    ajouter_parametres_camera(def)
}

definir_noeud!(definition);
