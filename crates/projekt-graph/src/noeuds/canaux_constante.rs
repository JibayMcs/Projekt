//! Constante : plusieurs canaux nommés à valeur fixe.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("canaux.constante", "Constante", "Canaux")
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(ParamDef::new(
            "canaux",
            "Canaux (nom = valeur, séparés par ;)",
            ParamValue::Texte("valeur = 1".into()),
        ))
}

definir_noeud!(definition);
