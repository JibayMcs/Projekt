//! Composition de deux textures avec un mode de fusion.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.composite", "Composite", "Texture")
        .avec_entree("dessous", PortType::Texture)
        .avec_entree("dessus", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("mode", "Mode", ParamValue::Int(0)).choix(&[
            "Normal",
            "Addition",
            "Soustraction",
            "Multiplication",
            "Écran",
            "Superposition",
            "Différence",
            "Éclaircir",
            "Assombrir",
        ]))
        .avec_parametre(ParamDef::new("opacite", "Opacité du dessus", ParamValue::Float(1.0)).plage(0.0, 1.0))
}

definir_noeud!(definition);
