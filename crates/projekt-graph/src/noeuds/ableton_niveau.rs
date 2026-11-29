//! Ableton niveau : niveaux RMS et crête d'un slot Ableton.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("ableton.niveau", "Ableton niveau", "Ableton").avec_canal("rms").avec_canal("peak")
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(ParamDef::new("slot", "Slot Ableton", ParamValue::Int(1)).plage(1.0, 16.0))
}

definir_noeud!(definition);
