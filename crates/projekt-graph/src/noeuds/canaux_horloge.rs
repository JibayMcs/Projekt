//! Horloge : temps, battements et mesures dérivés d'un tempo et d'une signature.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("canaux.horloge", "Horloge", "Canaux").avec_canal("temps").avec_canal("battement").avec_canal("mesure").avec_canal("phase_battement").avec_canal("phase_mesure")
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(ParamDef::new("tempo", "Tempo", ParamValue::Float(120.0)).plage(1.0, 400.0).unite("BPM"))
        .avec_parametre(ParamDef::new("numerateur", "Signature : numérateur", ParamValue::Int(4)).plage(1.0, 32.0))
        .avec_parametre(
            ParamDef::new("denominateur", "Signature : dénominateur (4 = noire)", ParamValue::Int(4)).plage(1.0, 32.0),
        )
}

definir_noeud!(definition);
