//! Ableton notes : notes jouées sur un slot Ableton, en enveloppe ou en frappe.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("ableton.notes", "Ableton notes", "Ableton").avec_canal("valeur").avec_canal("velocite").avec_canal("note")
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(ParamDef::new("slot", "Slot Ableton", ParamValue::Int(1)).plage(1.0, 16.0))
        .avec_parametre(ParamDef::new("note", "Note (-1 = toutes)", ParamValue::Int(-1)).plage(-1.0, 127.0))
        .avec_parametre(ParamDef::new("mode", "Mode", ParamValue::Int(0)).choix(&["Enveloppe", "Frappe"]))
        .avec_parametre(ParamDef::new("attaque", "Attaque", ParamValue::Float(0.05)).plage(0.0, 60.0).unite("s"))
        .avec_parametre(ParamDef::new("relache", "Relâche", ParamValue::Float(0.5)).plage(0.0, 60.0).unite("s"))
}

definir_noeud!(definition);
