//! Masque : applique une texture de masque à l'image, en alpha ou en multiplication.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.masque", "Masque", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_entree("masque", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(
            ParamDef::new("mode", "Application", ParamValue::Int(0)).choix(&["Alpha", "Multiplication"]),
        )
        .avec_parametre(ParamDef::new("inverser", "Inverser le masque", ParamValue::Bool(false)))
}

definir_noeud!(definition);
