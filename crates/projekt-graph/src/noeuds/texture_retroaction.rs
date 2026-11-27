//! Rétroaction : l'image précédente d'un nœud cible (ou de sa propre entrée), sans cycle.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.retroaction", "Rétroaction", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        // Identifiant du nœud cible (0 = aucun : image précédente de sa propre entrée).
        .avec_parametre(ParamDef::new("cible", "Nœud cible", ParamValue::Int(0)).plage(0.0, 1_000_000.0))
        .avec_parametre(ParamDef::new("reinitialiser", "Réinitialiser", ParamValue::Bool(false)))
        // Durée de vie de l'image précédente : elle est multipliée par exp(-dt / persistance) à
        // chaque évaluation, d'où des traînées de même durée quelle que soit la cadence. 0 = aucune
        // atténuation (persistance réglée par image par les nœuds en aval, comportement historique).
        .avec_parametre(ParamDef::new("persistance", "Persistance (secondes)", ParamValue::Float(0.0)).plage(0.0, 10.0))
}

definir_noeud!(definition);
