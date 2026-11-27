//! Incrustation luminance (luma key) : rend transparents les pixels trop sombres ou trop clairs.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.incrustation_luminance", "Incrustation luminance", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("bas", "Luma bas (0 à 1)", ParamValue::Float(0.1)).plage(0.0, 1.0))
        .avec_parametre(ParamDef::new("haut", "Luma haut (0 à 1)", ParamValue::Float(1.0)).plage(0.0, 1.0))
        .avec_parametre(ParamDef::new("douceur", "Douceur (0 à 1)", ParamValue::Float(0.05)).plage(0.0, 1.0))
        .avec_parametre(ParamDef::new("inverser", "Inverser la sélection", ParamValue::Bool(false)))
}

definir_noeud!(definition);
