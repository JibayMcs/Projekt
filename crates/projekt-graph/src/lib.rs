//! Modèle du graphe de nœuds de Projekt (Texture, Canaux, Géométrie, Valeur), sans GPU.
//!
//! Le graphe est une donnée sérialisable en JSON. Toute modification passe par
//! [`Command`], appliquée par [`History`] (unique API publique de modification, avec annulation) :
//! l'éditeur de nœuds et le futur serveur MCP partagent ainsi la même validation.
//!
//! Les types de nœuds sont déclarés un par fichier dans `src/noeuds/` (voir
//! `docs/ajouter-un-noeud.md`) et collectés par [`Registry::builtin`].

pub mod composant;
mod error;
mod graph;
mod history;
mod registry;
pub mod rangement;
pub mod resolution;
mod types;

// Fichiers de `src/noeuds/` : un module par fichier, découverts par build.rs.
mod noeuds {
    include!(concat!(env!("OUT_DIR"), "/noeuds.rs"));
}

#[cfg(test)]
mod tests;

pub use composant::{FichierComposant, ParamExpose};
pub use error::GraphError;
pub use graph::{Ableton, Applied, Command, CommentId, Commentaire, GenreCommentaire, Graph, Liaison, Link, Node, NodeId, PortRef};
pub use history::{History, Origin};
pub use registry::{EnregistrementNoeud, NodeKindDef, PortDef, Registry, registry};
pub use resolution::{FormatTexture, ModeResolution, SortieTexture};
pub use types::{ParamDef, ParamKind, ParamValue, PortType};

/// Réexporté pour [`definir_noeud!`] : les crates qui déclarent des nœuds n'en dépendent pas.
#[doc(hidden)]
pub use inventory;

/// Version du modèle de graphe (champ `version` du JSON).
pub const MODEL_VERSION: u32 = 1;
