//! Carte de couleurs : gradient de 2 à 5 couleurs sur la luminance, décalage animé et postérisation.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.carte_couleurs", "Carte de couleurs", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("nombre", "Nombre de couleurs (2 à 5)", ParamValue::Int(3)).plage(2.0, 5.0))
        .avec_parametre(ParamDef::new("couleur_1", "Couleur 1", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0])))
        .avec_parametre(ParamDef::new("couleur_2", "Couleur 2", ParamValue::Couleur([0.5, 0.1, 0.6, 1.0])))
        .avec_parametre(ParamDef::new("couleur_3", "Couleur 3", ParamValue::Couleur([1.0, 0.5, 0.1, 1.0])))
        .avec_parametre(ParamDef::new("couleur_4", "Couleur 4", ParamValue::Couleur([1.0, 0.95, 0.6, 1.0])))
        .avec_parametre(ParamDef::new("couleur_5", "Couleur 5", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0])))
        .avec_parametre(ParamDef::new("decalage", "Décalage (0 à 1)", ParamValue::Float(0.0)).plage(0.0, 1.0))
        .avec_parametre(
            ParamDef::new("vitesse", "Vitesse de défilement (tours par seconde)", ParamValue::Float(0.0)).plage(-2.0, 2.0),
        )
        .avec_parametre(
            ParamDef::new("posterisation", "Postérisation (niveaux, 0 = désactivée)", ParamValue::Int(0)).plage(0.0, 32.0),
        )
}

definir_noeud!(definition);
