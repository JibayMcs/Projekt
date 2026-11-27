//! Maths sur canaux : opération entre les canaux d'une entrée et un opérande (entrée `b` ou
//! paramètre), ou transformation (plage, valeur absolue).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("canaux.maths", "Maths", "Canaux")
        .avec_entree_optionnelle("a", PortType::Canaux)
        .avec_entree_optionnelle("b", PortType::Canaux)
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(
            ParamDef::new("operation", "Opération", ParamValue::Int(0)).choix(&[
                "Addition",
                "Soustraction",
                "Multiplication",
                "Division",
                "Minimum",
                "Maximum",
                "Plage (entrée vers sortie)",
                "Puissance",
                "Valeur absolue",
            ]),
        )
        .avec_parametre(ParamDef::new("operande", "Opérande (sans entrée b)", ParamValue::Float(1.0)))
        .avec_parametre(ParamDef::new("entree_min", "Plage d'entrée : min", ParamValue::Float(0.0)))
        .avec_parametre(ParamDef::new("entree_max", "Plage d'entrée : max", ParamValue::Float(1.0)))
        .avec_parametre(ParamDef::new("sortie_min", "Plage de sortie : min", ParamValue::Float(0.0)))
        .avec_parametre(ParamDef::new("sortie_max", "Plage de sortie : max", ParamValue::Float(1.0)))
}

definir_noeud!(definition);
