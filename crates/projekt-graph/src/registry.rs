//! Registry of node kinds: queryable data (the MCP will list it).
//!
//! Definitions are not listed here: each file of `src/nodes/` declares its own with
//! [`define_node!`](crate::define_node), and [`Registry::builtin`] collects them all.
//! Adding a node = adding a file.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::graph::Node;
use crate::resolution;
use crate::types::{ParamDef, ParamValue, PortType};

/// Input or output port of a node kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortDef {
    pub name: String,
    #[serde(rename = "type")]
    pub type_: PortType,
    /// An optional input may stay without a link.
    pub optional: bool,
}

/// Proportional crop of an input texture (node `texture.crop`): the four named
/// parameters hold proportions (0 to 1) removed from each edge. In the "Inherited"
/// resolution mode, the output has the size of the cropped input.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputFraming {
    pub left: String,
    pub right: String,
    pub top: String,
    pub bottom: String,
}

/// When the result of a node depends on the previous frames, so that an offline render has to
/// warm it up. Set with the `stateful*` methods of [`NodeKindDef`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Statefulness {
    #[default]
    Never,
    Always,
    /// Only when one of these parameters is bound.
    WhenBound(&'static [&'static str]),
    /// Only when this parameter is bound or greater than zero.
    WhenPositive(&'static str),
}

/// Definition of a node kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeKindDef {
    pub id: String,
    pub label: String,
    pub category: String,
    pub inputs: Vec<PortDef>,
    pub outputs: Vec<PortDef>,
    pub params: Vec<ParamDef>,
    /// Output resolution adjusted to the crop (absent for most nodes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framing: Option<InputFraming>,
    /// Structural node (component, component input or output): it organizes the graph
    /// but is never evaluated (the engine follows links through it).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub structural: bool,
    /// Names of the channels published by a Channels node, when they are fixed (empty
    /// otherwise: the channels then depend on the node parameters, or on a runtime computation).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<String>,
    /// Prefix of the numbered input family that grows with its use (empty: none). The kind
    /// declares `<prefix>1` to `<prefix>N`; `<prefix>N+1` and the following ones exist too
    /// (up to [`MAX_NUMBERED_INPUTS`]) and are presented one after the last linked one
    /// (see [`crate::Graph::inputs_of`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub growing_input: String,
    /// See [`Statefulness`]. Only used by the application, not part of the serialized catalog.
    #[serde(skip)]
    pub statefulness: Statefulness,
}

/// Highest number of an input of a growing family: only a guard against absurd port names, a
/// scene is bounded by memory long before it.
pub const MAX_NUMBERED_INPUTS: u32 = 4096;

impl NodeKindDef {
    /// Empty definition, to be completed with the `with_*` methods. The label is the text of
    /// `node.<id>.label` in the catalog, the category the text of `category.<category>`
    /// (`category` is an id: `texture`, `channels`, `geometry`...).
    pub fn new(id: &str, category: &str) -> Self {
        Self {
            id: id.into(),
            label: projekt_i18n::translate(&format!("node.{id}.label"), &[]),
            category: projekt_i18n::translate(&format!("category.{category}"), &[]),
            inputs: vec![],
            outputs: vec![],
            params: vec![],
            framing: None,
            structural: false,
            channels: vec![],
            growing_input: String::new(),
            statefulness: Statefulness::Never,
        }
    }

    /// Adds a growing family of optional inputs, `<prefix>1` to `<prefix><shown>` declared (see
    /// [`NodeKindDef::growing_input`]). A kind has at most one family.
    pub fn with_growing_inputs(mut self, prefix: &str, type_: PortType, shown: u32) -> Self {
        self.growing_input = prefix.into();
        for i in 1..=shown {
            self = self.with_optional_input(&format!("{prefix}{i}"), type_);
        }
        self
    }

    /// Number of the input `name` in the growing family (`object17`: 17), `None` if it is not
    /// part of it.
    pub fn growing_index(&self, name: &str) -> Option<u32> {
        if self.growing_input.is_empty() {
            return None;
        }
        let digits = name.strip_prefix(self.growing_input.as_str())?;
        // Canonical writing only: neither `object017` nor `object+1`.
        let i: u32 = digits.parse().ok().filter(|i| (1..=MAX_NUMBERED_INPUTS).contains(i))?;
        (i.to_string() == digits).then_some(i)
    }

    /// Declares a channel published by the kind (Channels node with fixed names).
    pub fn with_channel(mut self, name: &str) -> Self {
        self.channels.push(name.into());
        self
    }

    /// Marks the kind as structural (see [`NodeKindDef::structural`]).
    pub fn structural(mut self) -> Self {
        self.structural = true;
        self
    }

    /// The result depends on the previous frames (feedback, smoothing, counter...).
    pub fn stateful(mut self) -> Self {
        self.statefulness = Statefulness::Always;
        self
    }

    /// Stateful only when one of these parameters is bound (see [`Statefulness::WhenBound`]).
    pub fn stateful_when_bound(mut self, params: &'static [&'static str]) -> Self {
        self.statefulness = Statefulness::WhenBound(params);
        self
    }

    /// Stateful only when this parameter is bound or positive (see
    /// [`Statefulness::WhenPositive`]).
    pub fn stateful_when_positive(mut self, param: &'static str) -> Self {
        self.statefulness = Statefulness::WhenPositive(param);
        self
    }

    /// True if this node, of this kind, depends on the previous frames with its current
    /// parameters, bindings and expressions.
    pub fn keeps_state(&self, node: &Node) -> bool {
        let driven = |p: &str| node.bindings.contains_key(p) || node.expressions.contains_key(p);
        match self.statefulness {
            Statefulness::Never => false,
            Statefulness::Always => true,
            Statefulness::WhenBound(params) => params.iter().any(|p| driven(p)),
            Statefulness::WhenPositive(param) => {
                driven(param)
                    || match node.params.get(param) {
                        Some(ParamValue::Float(v)) => *v > 0.0,
                        Some(ParamValue::Int(v)) => *v > 0,
                        _ => false,
                    }
            }
        }
    }

    /// The output resolution follows the crop described by these four parameters.
    pub fn with_framing(mut self, left: &str, right: &str, top: &str, bottom: &str) -> Self {
        self.framing = Some(InputFraming { left: left.into(), right: right.into(), top: top.into(), bottom: bottom.into() });
        self
    }

    /// Adds a required input (evaluation reports an error while it is not linked).
    pub fn with_input(mut self, name: &str, type_: PortType) -> Self {
        self.inputs.push(PortDef { name: name.into(), type_, optional: false });
        self
    }

    /// Adds an optional input.
    pub fn with_optional_input(mut self, name: &str, type_: PortType) -> Self {
        self.inputs.push(PortDef { name: name.into(), type_, optional: true });
        self
    }

    pub fn with_output(mut self, name: &str, type_: PortType) -> Self {
        self.outputs.push(PortDef { name: name.into(), type_, optional: false });
        self
    }

    /// Adds a parameter, whose label and choices are looked up in the catalog for this kind.
    pub fn with_param(mut self, p: ParamDef) -> Self {
        let p = p.localized(Some(&self.id));
        self.params.push(p);
        self
    }

    pub fn input(&self, name: &str) -> Option<&PortDef> {
        self.inputs.iter().find(|p| p.name == name)
    }
    pub fn output(&self, name: &str) -> Option<&PortDef> {
        self.outputs.iter().find(|p| p.name == name)
    }
    pub fn param(&self, id: &str) -> Option<&ParamDef> {
        self.params.iter().find(|p| p.id == id)
    }

    /// True if the node produces a texture (at least one Texture output): it then carries
    /// the common resolution and format parameters (see [`crate::resolution`]).
    pub fn produces_texture(&self) -> bool {
        self.outputs.iter().any(|p| p.type_ == PortType::Texture)
    }
}

/// Registration of a node kind, submitted by [`define_node!`](crate::define_node).
pub struct NodeRegistration {
    pub definition: fn() -> NodeKindDef,
}

inventory::collect!(NodeRegistration);

/// Declares the definition of a node kind, from any file of the crate (in practice
/// `src/nodes/<name>.rs`). The argument is a `fn() -> NodeKindDef` function.
///
/// ```ignore
/// fn definition() -> NodeKindDef {
///     NodeKindDef::new("texture.example", "texture").with_output("output", PortType::Texture)
/// }
/// define_node!(definition);
/// ```
#[macro_export]
macro_rules! define_node {
    ($definition:path) => {
        $crate::inventory::submit! {
            $crate::NodeRegistration { definition: $definition }
        }
    };
}

/// Set of known node kinds.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Registry {
    kinds: BTreeMap<String, NodeKindDef>,
}

impl Registry {
    pub fn get(&self, id: &str) -> Option<&NodeKindDef> {
        self.kinds.get(id)
    }

    /// All kinds, sorted by id.
    pub fn list(&self) -> impl Iterator<Item = &NodeKindDef> {
        self.kinds.values()
    }

    /// Kinds of a category (used by the registry tests).
    #[cfg(test)]
    pub fn by_category(&self, category: &str) -> Vec<&NodeKindDef> {
        self.list().filter(|k| k.category == category).collect()
    }

    /// Adds a kind. A Texture node gets the common resolution and format parameters,
    /// after its own.
    pub fn register(&mut self, mut kind: NodeKindDef) {
        if kind.produces_texture() {
            for p in resolution::common_params() {
                if kind.param(&p.id).is_none() {
                    kind.params.push(p);
                }
            }
        }
        self.kinds.insert(kind.id.clone(), kind);
    }

    /// Registry of all nodes declared by [`define_node!`](crate::define_node).
    ///
    /// Panics if two definitions share the same id (programming error, caught by the
    /// tests).
    pub fn builtin() -> Self {
        let mut r = Self::default();
        for e in inventory::iter::<NodeRegistration> {
            let def = (e.definition)();
            assert!(r.get(&def.id).is_none(), "node kind `{}` defined twice", def.id);
            r.register(def);
        }
        r
    }
}

/// Global registry of the built-in kinds.
pub fn registry() -> &'static Registry {
    static REG: OnceLock<Registry> = OnceLock::new();
    REG.get_or_init(Registry::builtin)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The kinds an offline render warms up. A new stateful node adds its line here.
    #[test]
    fn stateful_kinds() {
        use Statefulness::{Always, WhenBound, WhenPositive};
        let marked: Vec<(&str, Statefulness)> = registry()
            .list()
            .filter(|k| k.statefulness != Statefulness::Never)
            .map(|k| (k.id.as_str(), k.statefulness))
            .collect();
        let expected = [
            ("audio.analysis", WhenPositive("smoothing")),
            ("channels.beat", Always),
            ("channels.counter", Always),
            ("channels.delay", Always),
            ("channels.envelope", Always),
            ("channels.hold", Always),
            ("channels.lag", Always),
            ("channels.script", Always),
            ("channels.smoothing", Always),
            ("channels.speed", Always),
            ("channels.spring", Always),
            ("channels.switch", WhenPositive("fade")),
            ("channels.timer", Always),
            ("channels.to_texture", WhenPositive("layout")),
            ("channels.trail", Always),
            ("channels.trigger", Always),
            ("channels.wave", WhenBound(&["frequency", "tempo"])),
            ("geometry.particles", Always),
            ("texture.compute", Always),
            ("texture.datamosh", Always),
            ("texture.depth_estimate", Always),
            ("texture.feedback", Always),
            ("texture.fluid", Always),
            ("texture.optical_flow", Always),
            ("texture.particles", Always),
            ("texture.reaction_diffusion", Always),
            ("texture.switch", WhenPositive("fade")),
            ("texture.time_cache", Always),
            ("texture.to_channels", WhenPositive("smoothing")),
        ];
        assert_eq!(marked, expected);
    }
}
