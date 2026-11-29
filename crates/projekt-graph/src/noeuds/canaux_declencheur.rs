//! Déclencheur : détecte le franchissement à la hausse d'un seuil et produit une impulsion
//! ou une enveloppe attaque / maintien / relâche.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("canaux.declencheur", "Déclencheur", "Canaux").avec_canal("declencheur")
        .avec_entree("entree", PortType::Canaux)
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(ParamDef::new("canal", "Canal suivi", ParamValue::Texte("valeur".into())))
        .avec_parametre(ParamDef::new("seuil", "Seuil", ParamValue::Float(0.5)))
        .avec_parametre(ParamDef::new("mode", "Mode", ParamValue::Int(0)).choix(&["Impulsion", "Enveloppe"]))
        .avec_parametre(ParamDef::new("duree", "Durée de l'impulsion", ParamValue::Float(0.25)).plage(0.0, 60.0).unite("s"))
        .avec_parametre(ParamDef::new("attaque", "Attaque", ParamValue::Float(0.05)).plage(0.0, 60.0).unite("s"))
        .avec_parametre(ParamDef::new("maintien", "Maintien", ParamValue::Float(0.5)).plage(0.0, 60.0).unite("s"))
        .avec_parametre(ParamDef::new("relache", "Relâche", ParamValue::Float(0.5)).plage(0.0, 60.0).unite("s"))
}

definir_noeud!(definition);
