//! Ableton transport : lecture, tempo, position et phases du transport de Live (Projekt Link).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("ableton.transport", "Ableton transport", "Ableton").avec_canal("playing").avec_canal("bpm").avec_canal("beats").avec_canal("beat").avec_canal("bar").avec_canal("pulse")
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(
            ParamDef::new("relache", "Relâche du pulse", ParamValue::Float(0.25)).plage(0.0, 10.0).unite("s"),
        )
}

definir_noeud!(definition);
