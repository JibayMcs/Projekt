//! Matériau : habille une géométrie (couleur, texture de couleur, émission, rugosité,
//! déplacement des sommets par une texture, shader WGSL optionnel) pour le nœud Rendu 3D.

use super::geometrie_commun::{SORTIE, flottant};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("geometrie.materiau", "Matériau", "Geometrie")
        .avec_entree("geometrie", PortType::Geometrie)
        .avec_entree_optionnelle("couleur", PortType::Texture)
        .avec_entree_optionnelle("emission", PortType::Texture)
        .avec_entree_optionnelle("deplacement", PortType::Texture)
        .avec_sortie(SORTIE, PortType::Geometrie)
        .avec_parametre(ParamDef::new("couleur", "Couleur", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0])))
        .avec_parametre(ParamDef::new("emission_couleur", "Couleur d'émission", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0])))
        .avec_parametre(flottant("emission_intensite", "Intensité d'émission (0 : aucune)", 0.0, 0.0, 100.0))
        .avec_parametre(flottant("rugosite", "Rugosité (0 brillant, 1 mat)", 0.5, 0.0, 1.0))
        .avec_parametre(flottant("deplacement", "Déplacement des sommets (unités)", 0.0, -100.0, 100.0))
        .avec_parametre(ParamDef::new(
            "shader",
            "Shader WGSL (fn materiau(s: Surface) -> Surface, vide : aucun)",
            ParamValue::Texte(String::new()),
        ))
}

definir_noeud!(definition);
