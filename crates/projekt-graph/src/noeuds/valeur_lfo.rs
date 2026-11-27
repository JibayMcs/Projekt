//! Oscillateur basse fréquence.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("valeur.lfo", "LFO", "Valeur")
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(
            ParamDef::new("forme", "Forme", ParamValue::Int(0)).choix(&["Sinus", "Triangle", "Carré", "Dent de scie"]),
        )
        .avec_parametre(ParamDef::new("frequence", "Fréquence", ParamValue::Float(1.0)).plage(0.0, 100.0).unite("Hz"))
        .avec_parametre(ParamDef::new("amplitude", "Amplitude", ParamValue::Float(1.0)).plage(0.0, 10.0))
}

definir_noeud!(definition);
