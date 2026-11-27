//! Erreurs de validation du graphe.

use crate::{NodeId, PortType};

/// Raison pour laquelle une commande ou un chargement est refusé.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum GraphError {
    #[error("type de nœud inconnu : {0}")]
    TypeNoeudInconnu(String),
    #[error("nœud inconnu : {0:?}")]
    NoeudInconnu(NodeId),
    #[error("le nœud {0:?} existe déjà")]
    NoeudExistant(NodeId),
    #[error("port inconnu « {port} » sur le nœud {node:?} (ou mauvais sens)")]
    PortInconnu { node: NodeId, port: String },
    #[error("ports incompatibles : {de:?} vers {vers:?}")]
    TypesIncompatibles { de: PortType, vers: PortType },
    #[error("l'entrée « {port} » du nœud {node:?} a déjà un lien")]
    EntreeOccupee { node: NodeId, port: String },
    #[error("ce lien créerait un cycle")]
    Cycle,
    #[error("lien introuvable")]
    LienIntrouvable,
    #[error("paramètre inconnu « {param} » pour le type {kind}")]
    ParametreInconnu { kind: String, param: String },
    #[error("valeur du mauvais type pour le paramètre « {0} »")]
    MauvaisTypeValeur(String),
    #[error("valeur hors plage pour le paramètre « {0} »")]
    HorsPlage(String),
    #[error("valeur non finie")]
    NonFinie,
    #[error("nom vide")]
    NomVide,
    #[error("version de graphe non prise en charge : {0}")]
    VersionNonSupportee(u32),
    #[error("JSON invalide : {0}")]
    Json(String),
}
