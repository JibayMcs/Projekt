//! Ableton macros : les huit macros d'un slot Ableton.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("ableton.macros", "Ableton macros", "Ableton").avec_canal("macro1").avec_canal("macro2").avec_canal("macro3").avec_canal("macro4").avec_canal("macro5").avec_canal("macro6").avec_canal("macro7").avec_canal("macro8")
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(ParamDef::new("slot", "Slot Ableton", ParamValue::Int(1)).plage(1.0, 16.0))
}

definir_noeud!(definition);
