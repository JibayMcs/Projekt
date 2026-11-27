//! Modèle du graphe de nœuds de Projekt (Texture, Canaux, Géométrie, Valeur), sans GPU.
//!
//! Le graphe est une donnée sérialisable en JSON. Toute modification passe par
//! [`Command`], appliquée par [`History`] (unique API publique de modification, avec annulation) :
//! l'éditeur de nœuds et le futur serveur MCP partagent ainsi la même validation.

mod error;
mod graph;
mod history;
mod registry;
mod types;

#[cfg(test)]
mod tests;

pub use error::GraphError;
pub use graph::{Applied, Command, Graph, Link, Node, NodeId, PortRef};
pub use history::History;
pub use registry::{NodeKindDef, PortDef, Registry, registry};
pub use types::{ParamDef, ParamKind, ParamValue, PortType};

/// Version du modèle de graphe (champ `version` du JSON).
pub const MODEL_VERSION: u32 = 1;
