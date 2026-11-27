//! Lissage : lag de montée et de descente, puis filtre passe-bas.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("canaux.lissage", "Lissage", "Canaux")
        .avec_entree("entree", PortType::Canaux)
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(ParamDef::new("montee", "Lag de montée", ParamValue::Float(0.0)).plage(0.0, 60.0).unite("s"))
        .avec_parametre(ParamDef::new("descente", "Lag de descente", ParamValue::Float(0.0)).plage(0.0, 60.0).unite("s"))
        .avec_parametre(
            ParamDef::new("passe_bas", "Passe-bas (0 = désactivé)", ParamValue::Float(0.0)).plage(0.0, 1000.0).unite("Hz"),
        )
}

definir_noeud!(definition);
