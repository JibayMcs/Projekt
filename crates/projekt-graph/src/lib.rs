//! Model of Projekt's node graph (Texture, Channels, Geometry, Value), without GPU.
//!
//! The graph is data serializable to JSON. Every modification goes through
//! [`Command`], applied by [`History`] (the only public modification API, with undo):
//! the node editor and the future MCP server thus share the same validation.
//!
//! Node kinds are declared one per file in `src/nodes/` (see
//! `docs/ajouter-un-noeud.md`) and collected by [`Registry::builtin`].

pub mod camera;
pub mod camera_warp;
pub mod component;
pub mod replicator;
mod error;
pub mod expression;
mod graph;
mod history;
mod registry;
pub mod arrange;
pub mod hands;
pub mod resolution;
pub mod panel;
pub mod projector_solve;
pub mod projectors;
pub mod quad_detect;
pub mod show;
pub mod structured_light;
pub mod surfaces;
mod types;

// Files of `src/nodes/`: one module per file, discovered by build.rs.
mod nodes {
    include!(concat!(env!("OUT_DIR"), "/nodes.rs"));
}

#[cfg(test)]
mod tests;

pub use component::{ComponentFile, ExposedParam};
pub use error::GraphError;
pub use expression::{Expression, KIND_TABLE, split_expression_key};
pub use graph::{Ableton, Applied, Command, CommentId, Comment, CommentKind, Graph, Binding, Link, Node, NodeId, PortRef};
pub use history::{History, Origin};
pub use registry::{NodeRegistration, NodeKindDef, PortDef, Registry, registry, Statefulness, MAX_NUMBERED_INPUTS};
pub use panel::{MidiKind, MidiTrigger, Panel, PanelId, TargetStatus, Widget, WidgetId, WidgetKind, WidgetTarget};
pub use show::{Cue, FadeCurve, Preset, PresetId, PresetValues, Show, interpolate};
pub use resolution::{TextureFormat, ResolutionMode, TextureOutput};
pub use types::{ParamDef, ParamKind, PathKind, ParamValue, PortType, color_component_key, hash_param_map, hash_params, regular_grid, resample_grid, split_binding_key};

/// Re-exported for [`define_node!`]: crates that declare nodes do not depend on it.
#[doc(hidden)]
pub use inventory;

/// Graph model version (`version` field of the JSON).
/// Version 2: JSON fields in English. Version 1 files are converted with
/// `scripts/migrate-projekt.py`.
pub const MODEL_VERSION: u32 = 2;
