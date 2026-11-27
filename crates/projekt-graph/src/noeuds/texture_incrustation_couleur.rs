//! Incrustation couleur (chroma key) : rend transparents les pixels proches d'une couleur clé.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.incrustation_couleur", "Incrustation couleur", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("couleur", "Couleur clé", ParamValue::Couleur([0.0, 1.0, 0.0, 1.0])))
        .avec_parametre(ParamDef::new("tolerance", "Tolérance (0 à 1)", ParamValue::Float(0.2)).plage(0.0, 1.0))
        .avec_parametre(ParamDef::new("douceur", "Douceur (0 à 1)", ParamValue::Float(0.1)).plage(0.0, 1.0))
        .avec_parametre(
            ParamDef::new("debordement", "Suppression du débordement (0 à 1)", ParamValue::Float(0.5)).plage(0.0, 1.0),
        )
        .avec_parametre(ParamDef::new("inverser", "Inverser la sélection", ParamValue::Bool(false)))
        .avec_parametre(
            ParamDef::new("mode_sortie", "Sortie", ParamValue::Int(0)).choix(&["Image avec alpha", "Masque"]),
        )
}

definir_noeud!(definition);
