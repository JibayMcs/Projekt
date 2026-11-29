//! Bruit doux 1D, déterministe en fonction du temps.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("canaux.bruit", "Bruit", "Canaux").avec_canal("bruit")
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(ParamDef::new("vitesse", "Vitesse", ParamValue::Float(0.5)).plage(0.0, 100.0).unite("Hz"))
        .avec_parametre(ParamDef::new("amplitude", "Amplitude", ParamValue::Float(1.0)).plage(0.0, 10.0))
        .avec_parametre(ParamDef::new("graine", "Graine", ParamValue::Int(0)).plage(0.0, 10000.0))
}

definir_noeud!(definition);
