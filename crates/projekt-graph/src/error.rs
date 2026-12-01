//! Graph validation errors.

use crate::{CommentId, NodeId, PortType};

/// Reason why a command or a load is rejected.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum GraphError {
    #[error("type de nœud inconnu : {0}")]
    UnknownNodeKind(String),
    #[error("nœud inconnu : {0:?}")]
    UnknownNode(NodeId),
    #[error("le nœud {0:?} existe déjà")]
    NodeExists(NodeId),
    #[error("port inconnu « {port} » sur le nœud {node:?} (ou mauvais sens)")]
    UnknownPort { node: NodeId, port: String },
    #[error("ports incompatibles : {de:?} vers {vers:?}")]
    IncompatibleTypes { de: PortType, vers: PortType },
    #[error("l'entrée « {port} » du nœud {node:?} a déjà un lien")]
    InputOccupied { node: NodeId, port: String },
    #[error("ce lien créerait un cycle")]
    Cycle,
    #[error("lien introuvable")]
    LinkNotFound,
    #[error("paramètre inconnu « {param} » pour le type {kind}")]
    UnknownParam { kind: String, param: String },
    #[error("valeur du mauvais type pour le paramètre « {0} »")]
    WrongValueType(String),
    #[error("valeur hors plage pour le paramètre « {0} »")]
    OutOfRange(String),
    #[error("valeur non finie")]
    NotFinite,
    #[error("nom vide")]
    EmptyName,
    #[error("version de graphe non prise en charge : {0}")]
    UnsupportedVersion(u32),
    #[error("identifiant du nœud {0:?} différent de sa clé dans le fichier")]
    InconsistentId(NodeId),
    #[error("compteur d'identifiants {next} incohérent : un nœud porte déjà l'identifiant {max}")]
    InconsistentCounter { next: u64, max: u64 },
    #[error("résolution invalide : {}x{} (chaque côté entre 1 et 8192)", .0[0], .0[1])]
    InvalidResolution([u32; 2]),
    #[error("le paramètre « {0} » n'est pas numérique : il ne peut pas être lié à un canal")]
    ParamNotBindable(String),
    #[error("le nœud {0:?} n'a pas de sortie Canaux : il ne peut pas servir de source de liaison")]
    SourceWithoutChannels(NodeId),
    #[error("nom de canal vide")]
    EmptyChannel,
    #[error("le paramètre « {0} » n'est lié à aucun canal")]
    BindingNotFound(String),
    #[error("commentaire inconnu : {0:?}")]
    UnknownComment(CommentId),
    #[error("le commentaire {0:?} existe déjà")]
    CommentExists(CommentId),
    #[error("identifiant du commentaire {0:?} différent de sa clé dans le fichier")]
    InconsistentComment(CommentId),
    #[error("taille de commentaire invalide (au moins 1 de chaque côté)")]
    InvalidSize,
    #[error("chemin introuvable : {0}")]
    PathNotFound(String),
    #[error("chemin ambigu : plusieurs nœuds s'appellent « {0} » (écrire nom#id)")]
    AmbiguousPath(String),
    #[error("le nœud {0:?} n'est pas un composant")]
    NotAComponent(NodeId),
    #[error("parent invalide pour le nœud {0:?} (un composant ne peut pas se contenir)")]
    InvalidParent(NodeId),
    #[error("une entrée ou une sortie de composant doit être dans un composant")]
    PortOutsideComponent,
    #[error("le composant a déjà un port « {0} »")]
    PortExists(String),
    #[error("aucun nœud sélectionné")]
    EmptySelection,
    #[error("les entrées et sorties d'un composant ne peuvent pas être groupées ni déplacées")]
    PortNotGroupable,
    #[error("les nœuds ne sont pas au même niveau")]
    DifferentLevels,
    #[error("une liaison de paramètre traverserait la frontière du composant")]
    BindingCrossesBoundary,
    #[error("un lien traverserait la frontière du composant")]
    LinkCrossesBoundary,
    #[error("ce paramètre est déjà exposé sur le composant")]
    ParamAlreadyExposed,
    #[error("aucun paramètre exposé « {0} »")]
    ExposureNotFound(String),
    #[error(
        "ancien format de fichier (version {0}) : les champs JSON sont maintenant en anglais ; convertissez-le avec scripts/migrate-projekt.py --in-place <fichier>"
    )]
    LegacyFormat(u32),
    #[error("JSON invalide : {0}")]
    Json(String),
}
