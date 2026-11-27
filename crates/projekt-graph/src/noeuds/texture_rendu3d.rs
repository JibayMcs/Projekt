//! Rendu 3D : plusieurs objets (géométrie, avec matériau si besoin), des lumières et une
//! caméra, rendus avec profondeur, brouillard, halo des objets émissifs et MSAA.

use super::canaux_camera3d::ajouter_parametres_camera;
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

/// Nombre d'entrées objet et lumière du nœud.
const OBJETS_MAX: usize = 16;
const LUMIERES_MAX: usize = 4;

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("texture.rendu3d", "Rendu 3D", "Texture");
    for i in 1..=OBJETS_MAX {
        def = def.avec_entree_optionnelle(&format!("objet{i}"), PortType::Geometrie);
    }
    for i in 1..=LUMIERES_MAX {
        def = def.avec_entree_optionnelle(&format!("lumiere{i}"), PortType::Geometrie);
    }
    def = def
        .avec_entree_optionnelle("camera", PortType::Canaux)
        .avec_entree_optionnelle("environnement", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("profondeur", "Test de profondeur (occlusion)", ParamValue::Bool(true)))
        .avec_parametre(ParamDef::new("proche", "Plan proche", ParamValue::Float(0.05)).plage(0.0001, 100.0))
        .avec_parametre(ParamDef::new("loin", "Plan lointain", ParamValue::Float(200.0)).plage(1.0, 100000.0))
        .avec_parametre(ParamDef::new("fond", "Couleur de fond", ParamValue::Couleur([0.02, 0.02, 0.04, 1.0])))
        .avec_parametre(
            ParamDef::new("environnement_intensite", "Luminosité de l'environnement", ParamValue::Float(1.0)).plage(0.0, 20.0),
        )
        .avec_parametre(ParamDef::new("brouillard", "Densité du brouillard (0 : aucun)", ParamValue::Float(0.0)).plage(0.0, 5.0))
        .avec_parametre(ParamDef::new("brouillard_couleur", "Couleur du brouillard", ParamValue::Couleur([0.05, 0.06, 0.09, 1.0])))
        .avec_parametre(ParamDef::new("halo", "Halo des objets émissifs (intensité)", ParamValue::Float(0.6)).plage(0.0, 10.0))
        .avec_parametre(
            ParamDef::new("halo_rayon", "Rayon du halo (pixels)", ParamValue::Float(16.0)).plage(1.0, 200.0).unite("px"),
        )
        .avec_parametre(ParamDef::new("msaa", "Anticrénelage", ParamValue::Int(1)).choix(&["Aucun", "MSAA x4"]))
        .avec_parametre(ParamDef::new(
            "eclairage_defaut",
            "Éclairage par défaut sans lumière reliée",
            ParamValue::Bool(true),
        ));
    ajouter_parametres_camera(def)
}

definir_noeud!(definition);
