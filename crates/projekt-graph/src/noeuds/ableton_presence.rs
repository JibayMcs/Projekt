//! Ableton présence : indique si le plugin Projekt Link d'un slot Ableton est connecté.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("ableton.presence", "Ableton présence", "Ableton").avec_canal("presence")
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(ParamDef::new("slot", "Slot Ableton", ParamValue::Int(1)).plage(1.0, 16.0))
}

definir_noeud!(definition);
