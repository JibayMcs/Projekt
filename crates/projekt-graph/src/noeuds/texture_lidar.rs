//! Lidar : nuage de points posé sur la profondeur d'une texture. Une ligne de balayage
//! parcourt l'image et révèle les points, qui restent visibles puis s'éteignent.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

use super::canaux_camera3d::ajouter_parametres_camera;

fn definition() -> NodeKindDef {
    let def = NodeKindDef::new("texture.lidar", "Lidar", "Texture")
        .avec_entree("profondeur", PortType::Texture)
        .avec_entree_optionnelle("couleur", PortType::Texture)
        .avec_entree_optionnelle("camera", PortType::Canaux)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(
            ParamDef::new("grille_largeur", "Points en largeur (2 à 512)", ParamValue::Int(256)).plage(2.0, 512.0),
        )
        .avec_parametre(
            ParamDef::new("grille_hauteur", "Points en hauteur (2 à 512)", ParamValue::Int(256)).plage(2.0, 512.0),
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
        .avec_parametre(
            ParamDef::new(
                "taille_point",
                "Taille des points (1 à 32 pixels)",
                ParamValue::Float(2.0),
            )
            .plage(1.0, 32.0)
            .unite("px"),
        )
        .avec_parametre(
            ParamDef::new(
                "balayage",
                "Vitesse du balayage (0 = sans balayage)",
                ParamValue::Float(0.5),
            )
            .plage(0.0, 10.0)
            .unite("Hz"),
        )
        .avec_parametre(
            ParamDef::new(
                "persistance",
                "Persistance des points (0 à 30 s)",
                ParamValue::Float(1.0),
            )
            .plage(0.0, 30.0)
            .unite("s"),
        )
        .avec_parametre(
            ParamDef::new(
                "bruit",
                "Bruit de mesure (fraction de la taille, 0 à 0,5)",
                ParamValue::Float(0.0),
            )
            .plage(0.0, 0.5),
        )
        .avec_parametre(
            ParamDef::new("source_couleur", "Couleur", ParamValue::Int(0)).choix(&["Par profondeur", "Texture"]),
        )
        .avec_parametre(ParamDef::new(
            "proche",
            "Couleur des points proches",
            ParamValue::Couleur([0.6, 1.0, 0.8, 1.0]),
        ))
        .avec_parametre(ParamDef::new(
            "loin",
            "Couleur des points lointains",
            ParamValue::Couleur([0.1, 0.2, 0.6, 1.0]),
        ))
        .avec_parametre(ParamDef::new(
            "fond",
            "Couleur de fond",
            ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]),
        ));
    ajouter_parametres_camera(def)
}

definir_noeud!(definition);
