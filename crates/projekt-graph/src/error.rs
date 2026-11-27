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
    #[error("chemin introuvable : {0}")]
    CheminIntrouvable(String),
    #[error("chemin ambigu : plusieurs nœuds s'appellent « {0} » (écrire nom#id)")]
    CheminAmbigu(String),
    #[error("le nœud {0:?} n'est pas un composant")]
    PasUnComposant(NodeId),
    #[error("parent invalide pour le nœud {0:?} (un composant ne peut pas se contenir)")]
    ParentInvalide(NodeId),
    #[error("une entrée ou une sortie de composant doit être dans un composant")]
    PortHorsComposant,
    #[error("le composant a déjà un port « {0} »")]
    PortExistant(String),
    #[error("aucun nœud sélectionné")]
    SelectionVide,
    #[error("les entrées et sorties d'un composant ne peuvent pas être groupées ni déplacées")]
    PortNonGroupable,
    #[error("les nœuds ne sont pas au même niveau")]
    NiveauxDifferents,
    #[error("une liaison de paramètre traverserait la frontière du composant")]
    LiaisonTraversante,
    #[error("un lien traverserait la frontière du composant")]
    LienTraversant,
    #[error("ce paramètre est déjà exposé sur le composant")]
    ParametreDejaExpose,
    #[error("aucun paramètre exposé « {0} »")]
    ExpositionIntrouvable(String),
    #[error("JSON invalide : {0}")]
    Json(String),
}
