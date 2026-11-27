//! Erreurs de validation du graphe.

use crate::{CommentId, NodeId, PortType};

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
    #[error("identifiant du nœud {0:?} différent de sa clé dans le fichier")]
    IdentifiantIncoherent(NodeId),
    #[error("compteur d'identifiants {suivant} incohérent : un nœud porte déjà l'identifiant {max}")]
    CompteurIncoherent { suivant: u64, max: u64 },
    #[error("résolution invalide : {}x{} (chaque côté entre 1 et 8192)", .0[0], .0[1])]
    ResolutionInvalide([u32; 2]),
    #[error("le paramètre « {0} » n'est pas numérique : il ne peut pas être lié à un canal")]
    ParametreNonLiable(String),
    #[error("le nœud {0:?} n'a pas de sortie Canaux : il ne peut pas servir de source de liaison")]
    SourceSansCanaux(NodeId),
    #[error("nom de canal vide")]
    CanalVide,
    #[error("le paramètre « {0} » n'est lié à aucun canal")]
    LiaisonIntrouvable(String),
    #[error("commentaire inconnu : {0:?}")]
    CommentaireInconnu(CommentId),
    #[error("le commentaire {0:?} existe déjà")]
    CommentaireExistant(CommentId),
    #[error("identifiant du commentaire {0:?} différent de sa clé dans le fichier")]
    CommentaireIncoherent(CommentId),
    #[error("taille de commentaire invalide (au moins 1 de chaque côté)")]
    TailleInvalide,
    #[error("JSON invalide : {0}")]
    Json(String),
}
