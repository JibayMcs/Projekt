//! Bruit de valeur animé.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.bruit", "Bruit", "Texture")
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("echelle", "Échelle", ParamValue::Float(4.0)).plage(0.01, 100.0))
        .avec_parametre(ParamDef::new("vitesse", "Vitesse", ParamValue::Float(0.1)).plage(-10.0, 10.0))
        .avec_parametre(ParamDef::new("graine", "Graine", ParamValue::Int(0)).plage(0.0, 65535.0))
}

definir_noeud!(definition);
