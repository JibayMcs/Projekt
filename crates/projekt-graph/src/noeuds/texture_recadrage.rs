//! Recadrage d'une texture, en proportion retirée de chaque bord. La résolution de sortie
//! (mode « Héritée ») est celle de l'entrée recadrée.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.recadrage", "Recadrage", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("gauche", "Gauche (0 à 0,99, proportion)", ParamValue::Float(0.0)).plage(0.0, 0.99))
        .avec_parametre(ParamDef::new("droite", "Droite (0 à 0,99, proportion)", ParamValue::Float(0.0)).plage(0.0, 0.99))
        .avec_parametre(ParamDef::new("haut", "Haut (0 à 0,99, proportion)", ParamValue::Float(0.0)).plage(0.0, 0.99))
        .avec_parametre(ParamDef::new("bas", "Bas (0 à 0,99, proportion)", ParamValue::Float(0.0)).plage(0.0, 0.99))
        .avec_cadrage("gauche", "droite", "haut", "bas")
}

definir_noeud!(definition);
