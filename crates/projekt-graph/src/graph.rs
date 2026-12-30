//! The graph, its commands and their validated application.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::component::{KIND_COMPONENT, KIND_INPUT, KIND_OUTPUT, PARAM_TYPE, ExposedParam, is_port_kind};
use crate::expression::Expression;
use crate::panel::{Panel, PanelId, Widget, WidgetId};
use crate::show::{Cue, Preset, PresetId, Show};
use crate::resolution::{LEGACY_RESOLUTION, DEFAULT_PROJECT_RESOLUTION, is_valid_resolution};
use crate::types::{ParamKind, ParamValue, hash_params};
use crate::{GraphError, MODEL_VERSION, registry};

/// Stable id of a node (increasing, never reused).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(pub u64);

/// Stable id of a comment or a frame (increasing, never reused).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CommentId(pub u64);

/// Kind of an editor annotation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentKind {
    /// Free text note.
    Note,
    /// Named colored frame, which visually groups the nodes it covers.
    Frame,
}

/// Note or frame placed in the editor. Has no effect on graph evaluation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub id: CommentId,
    pub kind: CommentKind,
    /// Name of the frame (empty for a note).
    #[serde(default)]
    pub title: String,
    /// Content of a note.
    #[serde(default)]
    pub text: String,
    /// Top-left corner, in graph coordinates.
    pub position: [f32; 2],
    /// Width and height, in graph coordinates.
    pub size: [f32; 2],
    /// RGBA color (not premultiplied).
    pub color: [u8; 4],
    /// Component the comment is placed in (absent: project root).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<NodeId>,
}

impl Comment {
    /// New comment (the id is assigned by the graph when it is added).
    pub fn new(kind: CommentKind, position: [f32; 2], size: [f32; 2]) -> Self {
        let (title, color) = match kind {
            CommentKind::Note => (String::new(), [250, 220, 90, 255]),
            CommentKind::Frame => (projekt_i18n::t!("graph.comment.frame_title"), [90, 150, 240, 255]),
        };
        Self { id: CommentId(0), kind, title, text: String::new(), position, size, color, parent: None }
    }

    fn validate(&self) -> Result<(), GraphError> {
        if !self.position.iter().chain(&self.size).all(|c| c.is_finite()) {
            return Err(GraphError::NotFinite);
        }
        if self.size.iter().any(|c| *c < 1.0) {
            return Err(GraphError::InvalidSize);
        }
        Ok(())
    }
}

/// End of a link: a port of a node.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PortRef {
    pub node: NodeId,
    pub port: String,
}

/// Link from an output (`from`) to an input (`to`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Link {
    pub from: PortRef,
    pub to: PortRef,
}

/// Binding of a numeric parameter to a channel of a Channels node: the parameter value
/// becomes `channel * scale + offset`, clamped by `range` if given. A binding is an
/// evaluation dependency (the source node is evaluated before the bound node).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Binding {
    /// Source node (which must have a Channels output).
    pub source: NodeId,
    /// Name of the channel read on the source node (checked at evaluation only).
    pub channel: String,
    pub scale: f32,
    pub offset: f32,
    /// `[min, max]` bounds applied after scale and offset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<[f32; 2]>,
}

impl Binding {
    pub fn new(source: NodeId, channel: &str) -> Self {
        Self { source, channel: channel.into(), scale: 1.0, offset: 0.0, range: None }
    }

    /// Parameter value for the channel value `v`.
    pub fn apply(&self, v: f32) -> f32 {
        let x = v * self.scale + self.offset;
        match self.range {
            Some([min, max]) => x.clamp(min.min(max), min.max(max)),
            None => x,
        }
    }

    fn validate(&self) -> Result<(), GraphError> {
        let finite = self.scale.is_finite()
            && self.offset.is_finite()
            && self.range.is_none_or(|p| p.iter().all(|c| c.is_finite()));
        if !finite {
            return Err(GraphError::NotFinite);
        }
        if self.channel.trim().is_empty() {
            return Err(GraphError::EmptyChannel);
        }
        Ok(())
    }
}

/// A node of the graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    pub kind: String,
    pub name: String,
    /// Position in the editor.
    pub position: [f32; 2],
    pub params: BTreeMap<String, ParamValue>,
    /// Parameters bound to a channel (absent from old files).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bindings: BTreeMap<String, Binding>,
    /// Parameters computed by an expression, by binding key (see [`crate::expression`]). A key has
    /// a binding or an expression, never both. Absent from old files.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub expressions: BTreeMap<String, Expression>,
    /// Component that contains the node (absent: project root, and old files).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<NodeId>,
    /// Internal parameters exposed on this component, by displayed name (components only).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub exposed: BTreeMap<String, ExposedParam>,
    /// Size of the node body in the editor, `[width, height]` in graph units (the preview
    /// fills it). Absent: the automatic size (see [`Node::SIZE_DEFAULT`]). Absent from old files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f32; 2]>,
}

impl Node {
    /// Smallest body size a node can be resized to, in graph units.
    pub const SIZE_MIN: [f32; 2] = [120.0, 68.0];
    /// Largest body size a node can be resized to, in graph units.
    pub const SIZE_MAX: [f32; 2] = [2048.0, 2048.0];
    /// Automatic body size of a node (no `size`), in graph units: the size of a thumbnail.
    pub const SIZE_DEFAULT: [f32; 2] = [168.0, 94.5];

    /// Body size of the node, in graph units: its `size`, or the automatic size.
    pub fn body_size(&self) -> [f32; 2] {
        self.size.unwrap_or(Self::SIZE_DEFAULT)
    }
}

/// Checks a body size: finite, and within [`Node::SIZE_MIN`] and [`Node::SIZE_MAX`].
fn check_size(size: [f32; 2]) -> Result<(), GraphError> {
    if !size.iter().all(|c| c.is_finite()) {
        return Err(GraphError::NotFinite);
    }
    let fits = (0..2).all(|i| (Node::SIZE_MIN[i]..=Node::SIZE_MAX[i]).contains(&size[i]));
    if fits { Ok(()) } else { Err(GraphError::InvalidSize) }
}

/// The only way to modify the graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Command {
    AddNode { kind: String, position: [f32; 2], name: Option<String> },
    RemoveNode { node: NodeId },
    Connect { from: (NodeId, String), to: (NodeId, String) },
    Disconnect { from: (NodeId, String), to: (NodeId, String) },
    SetParam { node: NodeId, param: String, value: ParamValue },
    MoveNode { node: NodeId, position: [f32; 2] },
    /// Sets the body size of a node (see [`Node::size`]); `None` restores the automatic size.
    /// Between [`Node::SIZE_MIN`] and [`Node::SIZE_MAX`].
    ResizeNode { node: NodeId, size: Option<[f32; 2]> },
    RenameNode { node: NodeId, name: String },
    /// Changes the project resolution (width, height), between 1 and `resolution::SIDE_MAX`.
    SetResolution { resolution: [u32; 2] },
    /// Replaces the project's Ableton settings (scene table, slot names).
    SetAbleton { ableton: Ableton },
    /// Reinserts a node (id kept) with its links: inverse of `RemoveNode` and canonical
    /// form of `AddNode` for replaying (redo) with the same id.
    RestoreNode { node: Node, links: Vec<Link> },
    /// Binds (or rebinds) a numeric parameter to a channel of a Channels node. The channel's
    /// existence is only checked at evaluation.
    BindParam { node: NodeId, param: String, binding: Binding },
    /// Removes a parameter's binding (the base value takes over again).
    UnbindParam { node: NodeId, param: String },
    /// Computes a parameter with an expression (built by [`Graph::parse_expression`]), in place
    /// of the expression or the binding of the same key. `BindParam` replaces it likewise.
    SetExpression { node: NodeId, param: String, expression: Expression },
    /// Removes a parameter's expression (the base value takes over again).
    RemoveExpression { node: NodeId, param: String },
    /// Adds a note or a frame (the id of the given comment is ignored).
    AddComment { comment: Comment },
    /// Reinserts a comment (id kept): inverse of `RemoveComment` and canonical form of
    /// `AddComment` for replaying.
    RestoreComment { comment: Comment },
    RemoveComment { id: CommentId },
    /// Replaces an existing comment (same id): text, color, position, size.
    UpdateComment { comment: Comment },
    /// Moves nodes of the same level into the component `parent` (root if `None`).
    /// Rejected if a link or a parameter binding would cross the boundary.
    Reparent { nodes: Vec<NodeId>, parent: Option<NodeId> },
    /// Groups nodes of the same level into a new component: links that cross the selection
    /// become ports (one input per source, one output per internal output linked to the
    /// outside). Replayed as a batch of primitive commands.
    Group { nodes: Vec<NodeId>, name: Option<String> },
    /// Ungroups a component: its content returns to its level, links that went through its
    /// ports are restored directly, and the component and its ports disappear.
    Ungroup { component: NodeId },
    /// Exposes the parameter `param` of the node `node` (contained in the component) on the
    /// component, under the name `name` (the parameter's label by default).
    ExposeParam { component: NodeId, node: NodeId, param: String, name: Option<String> },
    /// Removes an exposed parameter from the component (the internal parameter is unchanged).
    HideParam { component: NodeId, name: String },
    /// Captures the current parameter values of `nodes` (a component brings its whole content)
    /// as a new preset named `name`, at the end of the preset list. Replayed as `RestorePreset`.
    CapturePreset { name: String, nodes: Vec<NodeId> },
    /// Reinserts a preset (id kept) at position `index` of the list: inverse of `RemovePreset`
    /// and canonical form of `CapturePreset`.
    RestorePreset { preset: Preset, index: usize },
    /// Removes a preset, and the cues that recall it.
    RemovePreset { id: PresetId },
    /// Replaces an existing preset (same id): rename, new values.
    UpdatePreset { preset: Preset },
    /// Moves a preset to position `index` of the list.
    MovePreset { id: PresetId, index: usize },
    /// Replaces the whole cue list (add, remove, reorder, edit a cue). Every cue must recall an
    /// existing preset.
    SetCues { cues: Vec<Cue> },
    /// Adds a control panel at the end of the list (the ids of the given panel and of its
    /// widgets are ignored and assigned).
    AddPanel { panel: Panel },
    /// Reinserts a panel (id kept, widgets included) at position `index`: inverse of
    /// `RemovePanel` and canonical form of `AddPanel`.
    RestorePanel { panel: Panel, index: usize },
    /// Removes a panel with its widgets.
    RemovePanel { id: PanelId },
    RenamePanel { id: PanelId, name: String },
    /// Adds a widget at the end of a panel (the id of the given widget is ignored).
    AddWidget { panel: PanelId, widget: Widget },
    /// Reinserts a widget (id kept) at position `index` of the panel: inverse of
    /// `RemoveWidget` and canonical form of `AddWidget`.
    RestoreWidget { panel: PanelId, widget: Widget, index: usize },
    RemoveWidget { panel: PanelId, id: WidgetId },
    /// Replaces a whole widget (same id): kind, label, size, color, target, MIDI trigger.
    UpdateWidget { panel: PanelId, widget: Widget },
    /// Moves a widget to another top-left cell of its panel.
    MoveWidget { panel: PanelId, id: WidgetId, cell: [u32; 2] },
    /// Atomic batch: all or nothing.
    Batch(Vec<Command>),
}

/// Result of an applied command.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    /// Command that exactly undoes this one.
    pub inverse: Command,
    /// Form that can be replayed identically (`AddNode`s carry their id).
    pub forward: Command,
    /// Node created by an `AddNode` (the last of the batch, if any).
    pub created: Option<NodeId>,
    /// Touched nodes (modified, added, removed, or whose link changed).
    pub touched: Vec<NodeId>,
    /// Graph revision after the command.
    pub revision: u64,
}

/// Ableton settings of the project, absent from old files: scene table (`scene` command
/// of the Master Projekt Link) and the name given to each slot.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ableton {
    /// `.projekt` files of the scenes, relative to the project folder. Scene n (1 to 16) is
    /// entry n - 1; an empty entry designates no scene.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<String>,
    /// Name of each slot (1 to 16), shown in the UI's Ableton state.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slot_names: BTreeMap<u8, String>,
}

impl Ableton {
    /// Maximum number of scenes (`scene` command: 1 to 16).
    pub const SCENES_MAX: usize = 16;

    /// Relative path of scene n (1 to 16), if there is one.
    pub fn scene(&self, n: u8) -> Option<&str> {
        let i = (n as usize).checked_sub(1)?;
        self.scenes.get(i).map(String::as_str).filter(|s| !s.trim().is_empty())
    }

    /// Name of the slot (1 to 16), if set.
    pub fn slot_name(&self, slot: u8) -> Option<&str> {
        self.slot_names.get(&slot).map(String::as_str).filter(|s| !s.trim().is_empty())
    }

    /// True if nothing is set (the file then has no `ableton` field).
    pub fn is_empty(&self) -> bool {
        self.scenes.is_empty() && self.slot_names.is_empty()
    }
}

/// The node graph: serializable data.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Graph {
    pub version: u32,
    next_id: u64,
    pub(crate) nodes: BTreeMap<NodeId, Node>,
    pub(crate) links: BTreeSet<Link>,
    /// Project resolution: that of Texture nodes in "Project" mode, and of nodes in
    /// "Inherited" mode without a linked input. Absent from old files: it then equals
    /// [`LEGACY_RESOLUTION`], the resolution they were designed with.
    #[serde(default = "legacy_resolution")]
    resolution: [u32; 2],
    /// Editor notes and frames (absent from old files).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    comments: BTreeMap<CommentId, Comment>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    next_comment: u64,
    /// Ableton scene table and slot names (absent from old files).
    #[serde(default, skip_serializing_if = "Ableton::is_empty")]
    ableton: Ableton,
    /// Presets and cue list (absent from old files and from projects without presets).
    #[serde(default, skip_serializing_if = "Show::is_empty")]
    pub(crate) show: Show,
    /// Control panels (absent from old files and from projects without panels).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) panels: Vec<Panel>,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub(crate) next_panel: u64,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub(crate) next_widget: u64,
    #[serde(skip)]
    revision: u64,
    /// [`hash_params`] of the parameters of each node, so that the engine does not hash them
    /// again on every frame. Nodes are only modified inside this crate: loading fills it and
    /// [`Graph::apply`] refreshes the touched nodes.
    #[serde(skip)]
    pub(crate) params_hashes: BTreeMap<NodeId, u64>,
    /// Flattened view with the replicators instantiated, see [`Graph::expanded`] (`None`
    /// inside: the graph has no replicator and is its own view). Reset by every change.
    #[serde(skip)]
    pub(crate) expanded: std::sync::OnceLock<Option<std::sync::Arc<Graph>>>,
}

impl PartialEq for Graph {
    /// Equality on the data (the revision and the log are runtime state).
    fn eq(&self, o: &Self) -> bool {
        self.version == o.version
            && self.next_id == o.next_id
            && self.nodes == o.nodes
            && self.links == o.links
            && self.resolution == o.resolution
            && self.comments == o.comments
            && self.next_comment == o.next_comment
            && self.ableton == o.ableton
            && self.show == o.show
            // The panel and widget id counters are allocators: they never go back on undo.
            && self.panels == o.panels
    }
}

impl Default for Graph {
    fn default() -> Self {
        Self::new()
    }
}

// Feedback: no cycles for now. Later, an explicit feedback node (reading the previous
// frame) will be able to close a loop; `Connect` will then exempt it.

impl Graph {
    pub fn new() -> Self {
        Self {
            version: MODEL_VERSION,
            next_id: 1,
            nodes: BTreeMap::new(),
            links: BTreeSet::new(),
            resolution: DEFAULT_PROJECT_RESOLUTION,
            comments: BTreeMap::new(),
            next_comment: 1,
            ableton: Ableton::default(),
            show: Show::default(),
            panels: Vec::new(),
            next_panel: 1,
            next_widget: 1,
            revision: 0,
            params_hashes: BTreeMap::new(),
            expanded: std::sync::OnceLock::new(),
        }
    }

    /// Project resolution (width, height).
    pub fn resolution(&self) -> [u32; 2] {
        self.resolution
    }

    /// Ableton settings of the project (scene table, slot names).
    pub fn ableton(&self) -> &Ableton {
        &self.ableton
    }

    /// Id the next added node will get (to prepare a batch that creates several and links
    /// them, with `RestoreNode`).
    pub fn next_node_id(&self) -> NodeId {
        NodeId(self.next_id)
    }
    /// Id the next added comment will get.
    pub fn next_comment_id(&self) -> CommentId {
        CommentId(self.next_comment)
    }
    pub fn comment(&self, id: CommentId) -> Option<&Comment> {
        self.comments.get(&id)
    }
    pub fn comments(&self) -> impl Iterator<Item = &Comment> {
        self.comments.values()
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(&id)
    }
    pub fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.nodes.values()
    }
    /// Hash of the parameter values of a node (see [`hash_params`]), memorized: it only costs
    /// a lookup. 0 for an unknown node.
    pub fn params_hash(&self, id: NodeId) -> u64 {
        match self.params_hashes.get(&id) {
            Some(h) => *h,
            // Graph deserialized without `from_json`: nothing is memorized yet.
            None => self.nodes.get(&id).map_or(0, |n| hash_params(&n.params)),
        }
    }

    /// Refreshes the memorized hash of a node after it was added, modified or removed.
    fn rehash_params(&mut self, id: NodeId) {
        match self.nodes.get(&id) {
            Some(n) => self.params_hashes.insert(id, hash_params(&n.params)),
            None => self.params_hashes.remove(&id),
        };
    }
    pub fn links(&self) -> impl Iterator<Item = &Link> {
        self.links.iter()
    }
    /// Revision number, incremented on every successful command.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("graph serializes")
    }

    /// Reloads a graph and checks its consistency.
    pub fn from_json(json: &str) -> Result<Self, GraphError> {
        reject_legacy(json)?;
        let mut g: Graph = serde_json::from_str(json).map_err(|e| GraphError::Json(e.to_string()))?;
        if g.version == 0 || g.version > MODEL_VERSION {
            return Err(GraphError::UnsupportedVersion(g.version));
        }
        if !is_valid_resolution(g.resolution) {
            return Err(GraphError::InvalidResolution(g.resolution));
        }
        for (key, n) in &g.nodes {
            if n.id != *key {
                return Err(GraphError::InconsistentId(*key));
            }
        }
        if let Some(max) = g.nodes.keys().next_back().map(|k| k.0)
            && g.next_id <= max
        {
            return Err(GraphError::InconsistentCounter { next: g.next_id, max });
        }
        for (key, c) in &g.comments {
            if c.id != *key {
                return Err(GraphError::InconsistentComment(*key));
            }
            c.validate()?;
        }
        if let Some(max) = g.comments.keys().next_back().map(|k| k.0)
            && g.next_comment <= max
        {
            return Err(GraphError::InconsistentCounter { next: g.next_comment, max });
        }
        g.check_tree()?;
        for n in g.nodes.values() {
            g.check_placement(n)?;
        }
        for n in g.nodes.values() {
            if n.name.trim().is_empty() {
                return Err(GraphError::EmptyName);
            }
            if let Some(s) = n.size {
                check_size(s)?;
            }
            let def = registry().get(&n.kind).ok_or_else(|| GraphError::UnknownNodeKind(n.kind.clone()))?;
            for (k, v) in &n.params {
                let pd = def
                    .param(k)
                    .ok_or_else(|| GraphError::UnknownParam { kind: n.kind.clone(), param: k.clone() })?;
                pd.validate(v)?;
            }
        }
        // Links are revalidated one by one against those already accepted.
        let to_validate = std::mem::take(&mut g.links);
        for l in to_validate {
            match g.check_link(&l.from, &l.to) {
                Ok(()) => {}
                // A port of a replicator that lost its template (or that template's port): the
                // link is kept, it feeds nothing until the template comes back.
                Err(GraphError::UnknownPort { node, .. }) if g.is_replicator(node) => {}
                Err(e) => return Err(e),
            }
            g.links.insert(l);
        }
        // Bindings too, one by one (types, source, cycle).
        let mut bindings = vec![];
        for n in g.nodes.values_mut() {
            for (p, l) in std::mem::take(&mut n.bindings) {
                bindings.push((n.id, p, l));
            }
        }
        for (id, p, l) in bindings {
            g.check_binding(id, &p, &l)?;
            g.nodes.get_mut(&id).expect("node exists").bindings.insert(p, l);
        }
        // Expressions last, one by one too: a source absent from the graph is tolerated.
        let mut expressions = vec![];
        for n in g.nodes.values_mut() {
            for (p, e) in std::mem::take(&mut n.expressions) {
                expressions.push((n.id, p, e));
            }
        }
        for (id, p, mut e) in expressions {
            // Text edited by hand in the file: the names are resolved again.
            if crate::expression::citations(&e.text)?.len() != e.sources.len() {
                let level = g.parent_of(id);
                e.remap(|_, name| g.expression_source(level, name).ok());
            }
            g.check_expression(id, &p, &e)?;
            let n = g.nodes.get_mut(&id).expect("node exists");
            n.bindings.remove(&p);
            n.expressions.insert(p, e);
        }
        g.show.validate()?;
        g.validate_panels()?;
        g.params_hashes = g.nodes.iter().map(|(id, n)| (*id, hash_params(&n.params))).collect();
        Ok(g)
    }

    /// Applies a command after full validation; returns its inverse.
    /// On error, the graph is unchanged. Crate-internal: outside the crate, every
    /// modification goes through [`crate::History`], the only public command API.
    pub(crate) fn apply(&mut self, cmd: Command) -> Result<Applied, GraphError> {
        // The flattened view describes the graph before the change.
        self.expanded = std::sync::OnceLock::new();
        let composite = matches!(
            cmd,
            Command::Batch(_) | Command::RestoreNode { .. } | Command::RemoveNode { .. } | Command::Group { .. } | Command::Ungroup { .. }
        );
        let backup = composite.then(|| self.clone());
        match self.exec(cmd) {
            Ok(mut a) => {
                a.touched.sort();
                a.touched.dedup();
                for id in &a.touched {
                    self.rehash_params(*id);
                }
                self.revision += 1;
                a.revision = self.revision;
                Ok(a)
            }
            Err(e) => {
                if let Some(s) = backup {
                    *self = s;
                }
                Err(e)
            }
        }
    }

    fn exec(&mut self, cmd: Command) -> Result<Applied, GraphError> {
        let mut created = None;
        let (forward, inverse, touched) = match cmd {
            Command::AddNode { kind, position, name } => {
                check_pos(position)?;
                let def = registry().get(&kind).ok_or_else(|| GraphError::UnknownNodeKind(kind.clone()))?;
                if is_port_kind(&kind) {
                    return Err(GraphError::PortOutsideComponent);
                }
                let name = name.unwrap_or_else(|| def.label.clone());
                if name.trim().is_empty() {
                    return Err(GraphError::EmptyName);
                }
                let id = NodeId(self.next_id);
                if self.nodes.contains_key(&id) {
                    return Err(GraphError::NodeExists(id));
                }
                self.next_id += 1;
                let params = def.params.iter().map(|p| (p.id.clone(), p.default.clone())).collect();
                let node = Node {
                    id,
                    kind,
                    name,
                    position,
                    params,
                    bindings: BTreeMap::new(),
                    expressions: BTreeMap::new(),
                    parent: None,
                    exposed: BTreeMap::new(),
                    size: None,
                };
                self.nodes.insert(id, node.clone());
                created = Some(id);
                (Command::RestoreNode { node, links: vec![] }, Command::RemoveNode { node: id }, vec![id])
            }
            Command::RestoreNode { node, links } => {
                let id = node.id;
                if self.nodes.contains_key(&id) {
                    return Err(GraphError::NodeExists(id));
                }
                if node.name.trim().is_empty() {
                    return Err(GraphError::EmptyName);
                }
                let def = registry().get(&node.kind).ok_or_else(|| GraphError::UnknownNodeKind(node.kind.clone()))?;
                check_pos(node.position)?;
                for (k, v) in &node.params {
                    let pd = def
                        .param(k)
                        .ok_or_else(|| GraphError::UnknownParam { kind: node.kind.clone(), param: k.clone() })?;
                    pd.validate(v)?;
                }
                self.check_placement(&node)?;
                created = Some(id);
                self.next_id = self.next_id.max(id.0 + 1);
                let mut without_bindings = node.clone();
                without_bindings.bindings.clear();
                without_bindings.expressions.clear();
                self.nodes.insert(id, without_bindings);
                let mut touched = vec![id];
                for l in &links {
                    self.check_link(&l.from, &l.to)?;
                    self.links.insert(l.clone());
                    touched.push(l.from.node);
                    touched.push(l.to.node);
                }
                for (p, l) in &node.bindings {
                    self.check_binding(id, p, l)?;
                    self.nodes.get_mut(&id).expect("node exists").bindings.insert(p.clone(), l.clone());
                    touched.push(l.source);
                }
                for (p, e) in &node.expressions {
                    self.check_expression(id, p, e)?;
                    let n = self.nodes.get_mut(&id).expect("node exists");
                    if n.bindings.contains_key(p) {
                        return Err(GraphError::ExpressionNotAllowed(p.clone()));
                    }
                    n.expressions.insert(p.clone(), e.clone());
                    touched.extend(e.source_ids());
                }
                // Expressions that cited this node before its removal find it again.
                touched.extend(self.expression_readers(id));
                (Command::RestoreNode { node, links }, Command::RemoveNode { node: id }, touched)
            }
            Command::RemoveNode { node } => {
                if !self.nodes.contains_key(&node) {
                    return Err(GraphError::UnknownNode(node));
                }
                // A component takes its content with it (and restores it on undo).
                let mut touched = vec![node];
                let mut content = vec![];
                let children: Vec<NodeId> = self.children(Some(node)).map(|n| n.id).collect();
                for e in children {
                    let a = self.exec(Command::RemoveNode { node: e })?;
                    content.push(a.inverse);
                    touched.extend(a.touched);
                }
                // A component port also takes the outside links of its port with it.
                let links: Vec<Link> = if self.is_port(node) {
                    self.port_links(node)
                } else {
                    self.links.iter().filter(|l| l.from.node == node || l.to.node == node).cloned().collect()
                };
                let n = self.nodes.remove(&node).expect("node exists");
                for l in &links {
                    self.links.remove(l);
                    touched.push(l.from.node);
                    touched.push(l.to.node);
                }
                // Expressions that cite the node keep its id: they are in error until it is back.
                touched.extend(self.expression_readers(node));
                // Bindings from other nodes to this one disappear with it.
                let mut orphaned = vec![];
                for other in self.nodes.values_mut() {
                    let sources: Vec<String> =
                        other.bindings.iter().filter(|(_, l)| l.source == node).map(|(p, _)| p.clone()).collect();
                    for p in sources {
                        let l = other.bindings.remove(&p).expect("liaison");
                        orphaned.push(Command::BindParam { node: other.id, param: p, binding: l });
                        touched.push(other.id);
                    }
                }
                let restore = Command::RestoreNode { node: n, links };
                let inverse = if orphaned.is_empty() && content.is_empty() {
                    restore
                } else {
                    let mut v = vec![restore];
                    content.reverse();
                    v.extend(content);
                    v.extend(orphaned);
                    Command::Batch(v)
                };
                (Command::RemoveNode { node }, inverse, touched)
            }
            Command::Connect { from, to } => {
                self.check_link(&pref(&from), &pref(&to))?;
                self.links.insert(Link { from: pref(&from), to: pref(&to) });
                let t = vec![from.0, to.0];
                (Command::Connect { from: from.clone(), to: to.clone() }, Command::Disconnect { from, to }, t)
            }
            Command::Disconnect { from, to } => {
                let l = Link { from: pref(&from), to: pref(&to) };
                if !self.links.remove(&l) {
                    return Err(GraphError::LinkNotFound);
                }
                let t = vec![from.0, to.0];
                (Command::Disconnect { from: from.clone(), to: to.clone() }, Command::Connect { from, to }, t)
            }
            Command::SetParam { node, param, value } => {
                let n = self.nodes.get_mut(&node).ok_or(GraphError::UnknownNode(node))?;
                let def = registry().get(&n.kind).ok_or_else(|| GraphError::UnknownNodeKind(n.kind.clone()))?;
                let pd = def
                    .param(&param)
                    .ok_or_else(|| GraphError::UnknownParam { kind: n.kind.clone(), param: param.clone() })?;
                pd.validate(&value)?;
                let port = is_port_kind(&n.kind) && param == PARAM_TYPE;
                let previous = n.params.insert(param.clone(), value.clone()).unwrap_or_else(|| pd.default.clone());
                // Changing the type of a component port: its links must stay compatible.
                if port {
                    for l in self.port_links(node) {
                        let (from, to) = (self.port_def(&l.from, true)?, self.port_def(&l.to, false)?);
                        if from != to {
                            self.nodes.get_mut(&node).expect("node exists").params.insert(param.clone(), previous);
                            // A rejected command has no touched node to refresh.
                            self.rehash_params(node);
                            return Err(GraphError::IncompatibleTypes { from, to });
                        }
                    }
                }
                (
                    Command::SetParam { node, param: param.clone(), value },
                    Command::SetParam { node, param, value: previous },
                    vec![node],
                )
            }
            Command::BindParam { node, param, binding } => {
                self.check_binding(node, &param, &binding)?;
                let n = self.nodes.get_mut(&node).ok_or(GraphError::UnknownNode(node))?;
                let previous = n.bindings.insert(param.clone(), binding.clone());
                let mut touched = vec![node, binding.source];
                let inverse = match (previous, n.expressions.remove(&param)) {
                    (Some(l), _) => Command::BindParam { node, param: param.clone(), binding: l },
                    (None, Some(e)) => {
                        touched.extend(e.source_ids());
                        Command::SetExpression { node, param: param.clone(), expression: e }
                    }
                    (None, None) => Command::UnbindParam { node, param: param.clone() },
                };
                (Command::BindParam { node, param, binding }, inverse, touched)
            }
            Command::UnbindParam { node, param } => {
                let n = self.nodes.get_mut(&node).ok_or(GraphError::UnknownNode(node))?;
                let l = n.bindings.remove(&param).ok_or_else(|| GraphError::BindingNotFound(param.clone()))?;
                let touched = vec![node, l.source];
                (Command::UnbindParam { node, param: param.clone() }, Command::BindParam { node, param, binding: l }, touched)
            }
            Command::SetExpression { node, param, expression } => {
                self.check_expression(node, &param, &expression)?;
                let n = self.nodes.get_mut(&node).ok_or(GraphError::UnknownNode(node))?;
                let mut touched = vec![node];
                touched.extend(expression.source_ids());
                let previous = n.expressions.insert(param.clone(), expression.clone());
                let inverse = match (previous, n.bindings.remove(&param)) {
                    (Some(e), _) => {
                        touched.extend(e.source_ids());
                        Command::SetExpression { node, param: param.clone(), expression: e }
                    }
                    (None, Some(l)) => {
                        touched.push(l.source);
                        Command::BindParam { node, param: param.clone(), binding: l }
                    }
                    (None, None) => Command::RemoveExpression { node, param: param.clone() },
                };
                (Command::SetExpression { node, param, expression }, inverse, touched)
            }
            Command::RemoveExpression { node, param } => {
                let n = self.nodes.get_mut(&node).ok_or(GraphError::UnknownNode(node))?;
                let e = n.expressions.remove(&param).ok_or_else(|| GraphError::ExpressionNotFound(param.clone()))?;
                let touched = std::iter::once(node).chain(e.source_ids()).collect();
                (
                    Command::RemoveExpression { node, param: param.clone() },
                    Command::SetExpression { node, param, expression: e },
                    touched,
                )
            }
            Command::MoveNode { node, position } => {
                check_pos(position)?;
                let n = self.nodes.get_mut(&node).ok_or(GraphError::UnknownNode(node))?;
                let previous = std::mem::replace(&mut n.position, position);
                (Command::MoveNode { node, position }, Command::MoveNode { node, position: previous }, vec![node])
            }
            Command::ResizeNode { node, size } => {
                if let Some(s) = size {
                    check_size(s)?;
                }
                let n = self.nodes.get_mut(&node).ok_or(GraphError::UnknownNode(node))?;
                let previous = std::mem::replace(&mut n.size, size);
                (Command::ResizeNode { node, size }, Command::ResizeNode { node, size: previous }, vec![node])
            }
            Command::RenameNode { node, name } => {
                if name.trim().is_empty() {
                    return Err(GraphError::EmptyName);
                }
                let n = self.nodes.get(&node).ok_or(GraphError::UnknownNode(node))?.clone();
                let mut touched = vec![node];
                if is_port_kind(&n.kind) && n.name != name {
                    // The name of a component port is the port's name: its outside links follow.
                    let mut renamed = n.clone();
                    renamed.name = name.clone();
                    self.check_placement(&renamed)?;
                    let c = n.parent.expect("port is inside a component");
                    let outside: Vec<Link> = self
                        .links
                        .iter()
                        .filter(|l| {
                            (n.kind == KIND_INPUT && l.to.node == c && l.to.port == n.name)
                                || (n.kind == KIND_OUTPUT && l.from.node == c && l.from.port == n.name)
                        })
                        .cloned()
                        .collect();
                    for mut l in outside {
                        self.links.remove(&l);
                        if n.kind == KIND_INPUT { l.to.port = name.clone() } else { l.from.port = name.clone() }
                        touched.push(l.from.node);
                        touched.push(l.to.node);
                        self.links.insert(l);
                    }
                }
                let previous = std::mem::replace(&mut self.nodes.get_mut(&node).expect("node exists").name, name.clone());
                // The expressions that cite the node follow its name. The undo puts the exact
                // former texts back, whatever their escapes were.
                let mut texts = vec![];
                for id in self.expression_readers(node) {
                    for (param, e) in &mut self.nodes.get_mut(&id).expect("node exists").expressions {
                        let former = e.clone();
                        if e.rename(node, &previous, &name) {
                            texts.push(Command::SetExpression { node: id, param: param.clone(), expression: former });
                            touched.push(id);
                        }
                    }
                }
                let mut inverse = Command::RenameNode { node, name: previous };
                if !texts.is_empty() {
                    texts.insert(0, inverse);
                    inverse = Command::Batch(texts);
                }
                (Command::RenameNode { node, name }, inverse, touched)
            }
            Command::SetResolution { resolution } => {
                if !is_valid_resolution(resolution) {
                    return Err(GraphError::InvalidResolution(resolution));
                }
                let previous = std::mem::replace(&mut self.resolution, resolution);
                // Every node may depend on the project resolution.
                let touched = self.nodes.keys().copied().collect();
                (Command::SetResolution { resolution }, Command::SetResolution { resolution: previous }, touched)
            }
            Command::SetAbleton { ableton } => {
                // Nothing in the graph depends on these settings: no node is touched.
                let previous = std::mem::replace(&mut self.ableton, ableton.clone());
                (Command::SetAbleton { ableton }, Command::SetAbleton { ableton: previous }, Vec::new())
            }
            Command::AddComment { mut comment } => {
                comment.id = CommentId(self.next_comment);
                self.exec(Command::RestoreComment { comment })?.into_parts()
            }
            Command::RestoreComment { comment } => {
                comment.validate()?;
                let id = comment.id;
                if self.comments.contains_key(&id) {
                    return Err(GraphError::CommentExists(id));
                }
                self.next_comment = self.next_comment.max(id.0 + 1);
                self.comments.insert(id, comment.clone());
                (Command::RestoreComment { comment }, Command::RemoveComment { id }, vec![])
            }
            Command::RemoveComment { id } => {
                let c = self.comments.remove(&id).ok_or(GraphError::UnknownComment(id))?;
                (Command::RemoveComment { id }, Command::RestoreComment { comment: c }, vec![])
            }
            Command::UpdateComment { comment } => {
                comment.validate()?;
                let id = comment.id;
                let slot = self.comments.get_mut(&id).ok_or(GraphError::UnknownComment(id))?;
                let previous = std::mem::replace(slot, comment.clone());
                (Command::UpdateComment { comment }, Command::UpdateComment { comment: previous }, vec![])
            }
            Command::Reparent { nodes, parent } => {
                let previous = self.reparent(&nodes, parent)?;
                let touched = nodes.clone();
                (Command::Reparent { nodes: nodes.clone(), parent }, Command::Reparent { nodes, parent: previous }, touched)
            }
            Command::Group { nodes, name } => {
                let (plan, c) = self.group_plan(&nodes, name)?;
                let a = self.exec(Command::Batch(plan))?;
                created = Some(c);
                a.into_parts()
            }
            Command::Ungroup { component } => {
                let plan = self.ungroup_plan(component)?;
                self.exec(Command::Batch(plan))?.into_parts()
            }
            Command::ExposeParam { component, node, param, name } => {
                let c = self.nodes.get(&component).ok_or(GraphError::UnknownNode(component))?;
                if c.kind != KIND_COMPONENT {
                    return Err(GraphError::NotAComponent(component));
                }
                if !self.is_descendant(node, component) {
                    return Err(GraphError::UnknownNode(node));
                }
                let n = self.nodes.get(&node).ok_or(GraphError::UnknownNode(node))?;
                let def = registry().get(&n.kind).ok_or_else(|| GraphError::UnknownNodeKind(n.kind.clone()))?;
                let pd = def
                    .param(&param)
                    .ok_or_else(|| GraphError::UnknownParam { kind: n.kind.clone(), param: param.clone() })?;
                let name = name.unwrap_or_else(|| pd.label.clone());
                if name.trim().is_empty() {
                    return Err(GraphError::EmptyName);
                }
                let c = self.nodes.get_mut(&component).expect("composant");
                if c.exposed.contains_key(&name) || c.exposed.values().any(|e| e.node == node && e.param == param) {
                    return Err(GraphError::ParamAlreadyExposed);
                }
                c.exposed.insert(name.clone(), ExposedParam { node, param: param.clone() });
                (
                    Command::ExposeParam { component, node, param, name: Some(name.clone()) },
                    Command::HideParam { component, name },
                    vec![component],
                )
            }
            Command::HideParam { component, name } => {
                let c = self.nodes.get_mut(&component).ok_or(GraphError::UnknownNode(component))?;
                let e = c.exposed.remove(&name).ok_or_else(|| GraphError::ExposureNotFound(name.clone()))?;
                (
                    Command::HideParam { component, name: name.clone() },
                    Command::ExposeParam { component, node: e.node, param: e.param, name: Some(name) },
                    vec![component],
                )
            }
            Command::CapturePreset { .. }
            | Command::RestorePreset { .. }
            | Command::RemovePreset { .. }
            | Command::UpdatePreset { .. }
            | Command::MovePreset { .. }
            | Command::SetCues { .. } => self.exec_show(cmd)?,
            Command::AddPanel { .. }
            | Command::RestorePanel { .. }
            | Command::RemovePanel { .. }
            | Command::RenamePanel { .. }
            | Command::AddWidget { .. }
            | Command::RestoreWidget { .. }
            | Command::RemoveWidget { .. }
            | Command::UpdateWidget { .. }
            | Command::MoveWidget { .. } => {
                let (forward, inverse) = self.exec_panel(cmd)?;
                (forward, inverse, vec![])
            }
            Command::Batch(cmds) => {
                let (mut fw, mut inv, mut touched) = (vec![], vec![], vec![]);
                for c in cmds {
                    let a = self.exec(c)?;
                    fw.push(a.forward);
                    inv.push(a.inverse);
                    touched.extend(a.touched);
                    if a.created.is_some() {
                        created = a.created;
                    }
                }
                inv.reverse();
                (Command::Batch(fw), Command::Batch(inv), touched)
            }
        };
        Ok(Applied { inverse, forward, created, touched, revision: self.revision })
    }

    /// Validates a link: existing ports, direction, types, free input, no cycle.
    fn check_link(&self, from: &PortRef, to: &PortRef) -> Result<(), GraphError> {
        let output = self.port_def(from, true)?;
        let input = self.port_def(to, false)?;
        if output != input {
            return Err(GraphError::IncompatibleTypes { from: output, to: input });
        }
        if self.links.iter().any(|l| l.to == *to) {
            return Err(GraphError::InputOccupied { node: to.node, port: to.port.clone() });
        }
        if self.parent_of(from.node) != self.parent_of(to.node) {
            return Err(GraphError::DifferentLevels);
        }
        // Cycle in the flattened graph: through component ports.
        if from.node == to.node || self.reaches(self.arrival(to), self.departure(from)) {
            return Err(GraphError::Cycle);
        }
        Ok(())
    }

    /// Validates the binding of parameter `param` of `node`: existing node and parameter,
    /// numeric parameter, source with a Channels output, no cycle.
    fn check_binding(&self, node: NodeId, param: &str, l: &Binding) -> Result<(), GraphError> {
        l.validate()?;
        let n = self.nodes.get(&node).ok_or(GraphError::UnknownNode(node))?;
        let def = registry().get(&n.kind).ok_or_else(|| GraphError::UnknownNodeKind(n.kind.clone()))?;
        // The copies are instantiated once per change of the graph, not per frame.
        if n.kind == crate::replicator::KIND_REPLICATOR {
            return Err(GraphError::ParamNotBindable(param.to_string()));
        }
        // A colour component (`c1.g`) binds the colour parameter `c1`.
        let (base, component) = crate::split_binding_key(param);
        let pd = def
            .param(base)
            .ok_or_else(|| GraphError::UnknownParam { kind: n.kind.clone(), param: base.to_string() })?;
        let bindable = match component {
            Some(_) => pd.type_ == ParamKind::Color,
            None => matches!(pd.type_, ParamKind::Float | ParamKind::Int | ParamKind::Vec2 | ParamKind::Vec3 | ParamKind::Color),
        };
        if !bindable {
            return Err(GraphError::ParamNotBindable(param.to_string()));
        }
        let src = self.nodes.get(&l.source).ok_or(GraphError::UnknownNode(l.source))?;
        if src.parent != n.parent {
            return Err(GraphError::DifferentLevels);
        }
        let sdef = registry().get(&src.kind).ok_or_else(|| GraphError::UnknownNodeKind(src.kind.clone()))?;
        if !sdef.outputs.iter().any(|s| s.type_ == crate::PortType::Channels) {
            return Err(GraphError::SourceWithoutChannels(l.source));
        }
        // The binding adds the edge source -> node: cycle if node already reaches source.
        if l.source == node || self.reaches(node, l.source) {
            return Err(GraphError::Cycle);
        }
        Ok(())
    }

    /// Computed nodes `n` depends on, going through component ports: effective sources of
    /// its inputs, sources of its parameter bindings and nodes cited by its expressions.
    fn upstream(&self, n: NodeId) -> Vec<NodeId> {
        let mut v: Vec<NodeId> = self.effective_inputs(n).into_values().collect();
        if let Some(node) = self.nodes.get(&n) {
            v.extend(node.bindings.values().map(|l| l.source));
            // A cited node can be gone: it is then reported by the engine, not waited for.
            v.extend(node.expressions.values().flat_map(Expression::source_ids).filter(|s| self.nodes.contains_key(s)));
        }
        v
    }

    /// Nodes with an expression that cites `n`.
    fn expression_readers(&self, n: NodeId) -> Vec<NodeId> {
        self.nodes
            .values()
            .filter(|x| x.expressions.values().flat_map(Expression::source_ids).any(|s| s == n))
            .map(|x| x.id)
            .collect()
    }

    /// Nodes that directly depend on `n` in the flattened graph: targets of its outgoing
    /// links (the matching component input when the target is a component), outside
    /// targets of a component output, and nodes bound to it or that cite it in an expression.
    fn downstream(&self, n: NodeId) -> Vec<NodeId> {
        let mut v: Vec<NodeId> = self.links.iter().filter(|l| l.from.node == n).map(|l| self.arrival(&l.to)).collect();
        if let Some(node) = self.nodes.get(&n)
            && node.kind == KIND_OUTPUT
            && let Some(c) = node.parent
        {
            v.extend(self.links.iter().filter(|l| l.from.node == c && l.from.port == node.name).map(|l| self.arrival(&l.to)));
        }
        v.extend(self.nodes.values().filter(|x| x.bindings.values().any(|l| l.source == n)).map(|x| x.id));
        v.extend(self.expression_readers(n));
        v
    }

    fn port_def(&self, p: &PortRef, output: bool) -> Result<crate::PortType, GraphError> {
        let n = self.nodes.get(&p.node).ok_or(GraphError::UnknownNode(p.node))?;
        let def = registry().get(&n.kind).ok_or_else(|| GraphError::UnknownNodeKind(n.kind.clone()))?;
        if n.kind == crate::replicator::KIND_REPLICATOR {
            return self
                .replicator_port_type(p.node, &p.port, output)
                .ok_or_else(|| GraphError::UnknownPort { node: p.node, port: p.port.clone() });
        }
        // An input of a growing family exists even before it is presented (loading, undo, MCP).
        if !output
            && def.growing_index(&p.port).is_some()
            && let Some(first) = def.inputs.iter().find(|d| def.growing_index(&d.name).is_some())
        {
            return Ok(first.type_);
        }
        let ports = if output { self.outputs_of(p.node) } else { self.inputs_of(p.node) };
        ports
            .into_iter()
            .find(|d| d.name == p.port)
            .map(|d| d.type_)
            .ok_or_else(|| GraphError::UnknownPort { node: p.node, port: p.port.clone() })
    }

    /// True if `target` is reachable from `start` by following links downstream.
    pub(crate) fn reaches(&self, start: NodeId, target: NodeId) -> bool {
        let mut seen = BTreeSet::new();
        let mut stack = vec![start];
        while let Some(n) = stack.pop() {
            if n == target {
                return true;
            }
            if seen.insert(n) {
                stack.extend(self.downstream(n));
            }
        }
        false
    }

    /// True if `id` is a structural node (component or port): it is not computed, see
    /// [`Graph::evaluation_order`].
    pub fn is_structural(&self, id: NodeId) -> bool {
        self.nodes.get(&id).is_some_and(|n| registry().get(&n.kind).is_some_and(|d| d.structural))
    }

    /// Topological order (upstream first) of the computed nodes needed by the given output
    /// nodes. Structural nodes (components and their ports) never appear: links are
    /// followed through them. This is the order of every link, whatever the operators need
    /// (see `Operator::needed_inputs` in the engine, which prunes it per frame).
    pub fn evaluation_order(&self, outputs: &[NodeId]) -> Result<Vec<NodeId>, GraphError> {
        // 0 = in progress, 1 = done
        fn visit(g: &Graph, n: NodeId, state: &mut BTreeMap<NodeId, u8>, order: &mut Vec<NodeId>) -> Result<(), GraphError> {
            if !g.nodes.contains_key(&n) {
                return Err(GraphError::UnknownNode(n));
            }
            match state.get(&n) {
                Some(1) => return Ok(()),
                Some(_) => return Err(GraphError::Cycle),
                None => {}
            }
            state.insert(n, 0);
            let upstream = g.upstream(n);
            for a in upstream {
                visit(g, a, state, order)?;
            }
            state.insert(n, 1);
            order.push(n);
            Ok(())
        }
        let (mut state, mut order) = (BTreeMap::new(), vec![]);
        for &s in outputs {
            if self.is_structural(s) {
                continue;
            }
            visit(self, s, &mut state, &mut order)?;
        }
        Ok(order)
    }
}

impl Applied {
    fn into_parts(self) -> (Command, Command, Vec<NodeId>) {
        (self.forward, self.inverse, self.touched)
    }
}

fn one() -> u64 {
    1
}

fn is_one(n: &u64) -> bool {
    *n == 1
}

fn legacy_resolution() -> [u32; 2] {
    LEGACY_RESOLUTION
}

fn pref(p: &(NodeId, String)) -> PortRef {
    PortRef { node: p.0, port: p.1.clone() }
}

fn check_pos(p: [f32; 2]) -> Result<(), GraphError> {
    if p.iter().all(|c| c.is_finite()) { Ok(()) } else { Err(GraphError::NotFinite) }
}

#[cfg(test)]
mod tests_ableton {
    use super::*;

    fn settings() -> Ableton {
        Ableton {
            scenes: vec!["scenes/intro.projekt".into(), String::new(), "scenes/drop.projekt".into()],
            slot_names: BTreeMap::from([(1, "Kick".to_string()), (2, "  ".to_string())]),
        }
    }

    #[test]
    fn scene_n_is_entry_n_minus_one() {
        let a = settings();
        assert_eq!(a.scene(1), Some("scenes/intro.projekt"));
        assert_eq!(a.scene(2), None, "entrée vide : aucune scène");
        assert_eq!(a.scene(3), Some("scenes/drop.projekt"));
        assert_eq!(a.scene(0), None);
        assert_eq!(a.scene(4), None);
        assert_eq!(a.slot_name(1), Some("Kick"));
        assert_eq!(a.slot_name(2), None, "nom blanc : ignoré");
    }

    #[test]
    fn graph_without_settings_does_not_write_them() {
        let g = Graph::new();
        assert!(!g.to_json().contains("ableton"));
        let old = Graph::from_json(&g.to_json()).unwrap();
        assert!(old.ableton().is_empty());
    }

    #[test]
    fn settings_round_trip_through_json() {
        let mut g = Graph::new();
        g.apply(Command::SetAbleton { ableton: settings() }).unwrap();
        let json = g.to_json();
        let reloaded = Graph::from_json(&json).unwrap();
        assert_eq!(reloaded.ableton(), &settings());
        assert_eq!(reloaded, g);
    }

    #[test]
    fn a_command_can_be_undone_and_replayed() {
        let mut g = Graph::new();
        let a = g.apply(Command::SetAbleton { ableton: settings() }).unwrap();
        assert!(a.touched.is_empty());
        g.apply(a.inverse.clone()).unwrap();
        assert!(g.ableton().is_empty());
        g.apply(a.forward.clone()).unwrap();
        assert_eq!(g.ableton(), &settings());
    }
}

/// Rejects files of an earlier format version (French JSON fields), before any reading:
/// they would not load, and the message points to the conversion script.
pub(crate) fn reject_legacy(json: &str) -> Result<(), GraphError> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Ok(());
    };
    let legacy_format = value.get("format").and_then(|f| f.as_str()) == Some("projekt.composant");
    match value.get("version").and_then(|v| v.as_u64()) {
        Some(v) if v >= 1 && v < u64::from(MODEL_VERSION) => Err(GraphError::LegacyFormat(v as u32)),
        _ if legacy_format => Err(GraphError::LegacyFormat(1)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests_params_hash {
    use super::*;
    use crate::History;

    fn assert_up_to_date(g: &Graph) {
        assert_eq!(g.params_hashes.len(), g.nodes.len());
        for n in g.nodes() {
            assert_eq!(g.params_hash(n.id), hash_params(&n.params), "node {}", n.id.0);
        }
    }

    #[test]
    fn memorized_hashes_follow_every_modification() {
        let mut h = History::new(Graph::new());
        let add = |h: &mut History| {
            let cmd = Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None };
            h.apply(cmd).unwrap().created.unwrap()
        };
        let (a, b) = (add(&mut h), add(&mut h));
        assert_up_to_date(h.graph());
        assert_eq!(h.graph().params_hash(a), h.graph().params_hash(b));

        let before = h.graph().params_hash(a);
        let color = ParamValue::Color([0.25, 0.5, 0.75, 1.0]);
        h.apply(Command::SetParam { node: a, param: "color".into(), value: color }).unwrap();
        assert_ne!(h.graph().params_hash(a), before);
        assert_up_to_date(h.graph());
        h.undo().unwrap();
        assert_eq!(h.graph().params_hash(a), before);
        h.redo().unwrap();
        assert_up_to_date(h.graph());

        for cmd in [Command::Group { nodes: vec![a, b], name: None }, Command::RemoveNode { node: a }] {
            h.apply(cmd).unwrap();
            assert_up_to_date(h.graph());
            h.undo().unwrap();
            assert_up_to_date(h.graph());
        }

        let loaded = Graph::from_json(&h.graph().to_json()).unwrap();
        assert_up_to_date(&loaded);
        assert_eq!(loaded.params_hash(a), h.graph().params_hash(a));
    }

    #[test]
    fn floats_are_hashed_by_their_bits() {
        let hash = |v: ParamValue| hash_params(&BTreeMap::from([("p".to_string(), v)]));
        assert_ne!(hash(ParamValue::Float(0.0)), hash(ParamValue::Float(-0.0)));
        assert_eq!(hash(ParamValue::Float(f32::NAN)), hash(ParamValue::Float(-f32::NAN)));
        // Same bits in another type.
        assert_ne!(hash(ParamValue::Int(0)), hash(ParamValue::Float(0.0)));
        assert_ne!(hash(ParamValue::Text("a".into())), hash(ParamValue::Text("b".into())));
    }
}
