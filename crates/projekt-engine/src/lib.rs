//! Graph evaluation and wgpu rendering for Projekt.
//!
//! [`Engine`] evaluates a [`Graph`] frame by frame: the nodes needed by the requested
//! outputs are computed in topological order, and only those whose parameters, inputs or
//! resolution changed (or that depend on time) are recomputed.
//!
//! The engine knows no node type: each one has its own [`Operator`], declared by
//! [`operator!`] (or [`fullscreen!`]) in a file of `src/operators/` and created once per
//! node. Each Texture node owns a texture at its resolution and format (see
//! `projekt_graph::resolution`), taken from a pool and kept as long as the node is not
//! dirty. An operator error (invalid shader...) never stops rendering: it is carried by
//! the node, which keeps its last valid frame.

pub mod files;
mod ableton;
mod input;
mod compute;
mod cpu_timing;
mod gpu_state;
pub mod geometry;
mod headless;
pub mod gpu_errors;
mod gpu_timing;
mod bindings;
mod expressions;
mod pass_cache;
mod image_request;
pub use image_request::ImageRequest;
pub mod material;
// Point clouds and Gaussian splats: splat data model, unified point editing, PLY reader.
pub mod splats;
mod splat_render;
pub mod points;
/// 3D particles simulated on the GPU, carried by a geometry.
pub mod particles3d;
// Deformer stack of point geometries: deferred point edits, baked on the CPU on demand.
pub mod deform;
// WGSL port of the deformer stack and packing of a stack for the GPU.
pub mod deform_gpu;
// Depth estimated from a picture by a neural network, on its own thread.
pub mod depth_model;
// Depth cameras without driver: source trait, simulated scene, recordings.
pub mod depth_source;
// Art-Net and sACN packets, channel patching and the sending thread (`output.dmx`).
pub mod dmx;
pub mod ply;
/// Photoshop files of `texture.image_layers`.
pub mod psd;
// Channels received from the network: message parsing and the store of the network nodes.
pub mod net_channels;
// WebSocket client thread (`channels.websocket_in`, `output.websocket`).
pub mod websocket;
// Hand tracking: shared model, channels, gestures, skeleton and demo of the hand sources.
pub mod hands;
// Ultraleap LeapC, loaded at run time by the Leap Motion node.
pub mod leapc;
// Channel values to MIDI messages, without any port (`channels.midi_out`).
pub mod midi_map;
pub mod cues;
mod render3d;
mod operator;
mod fullscreen;
// Image sharing with other applications: NDI, Spout, v4l2loopback (docs/partage-video.md).
pub mod share;
// Subtitle files: parsing, writing and editing of the phrases (texture.subtitles and its editor).
pub mod subtitles;

// Files of `src/operators/`: one module per file, discovered by build.rs.
mod operators {
    include!(concat!(env!("OUT_DIR"), "/operators.rs"));
}

/// Warnings of the bindings and of the operator itself, on one line.
fn merge_warnings(bindings: Option<String>, own: Option<String>) -> Option<String> {
    match (bindings, own) {
        (Some(b), Some(o)) => Some(format!("{b} ; {o}")),
        (b, o) => b.or(o),
    }
}

#[cfg(test)]
mod tests;

pub use cpu_timing::{CPU_WINDOW, CpuCosts, NodeCpu, RollingTimes, TimeStats};

use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use projekt_graph::{TextureFormat, Graph, GraphError, NodeId, ParamValue, TextureOutput, registry};

/// Ableton state of the frame (Projekt Link): a frozen copy, see [`Engine::set_ableton`].
pub mod midi_input;
pub use midi_input::{Control as MidiControl, Heard as MidiHeard, Listener as MidiListener, input_devices as midi_input_devices, listen as midi_listen};
pub use projekt_link::{LinkSnapshot, LinkState};

/// Keyboard and mouse state of the frame, see [`Engine::set_input`].
pub use input::InputFrame;

pub use geometry::{Geometry, Instance, Mesh, Vertex};
pub use material::{LightKind, Light, Material};
pub use splats::{MAX_SPLATS, SplatCloud};
pub use headless::{Headless, BACKEND_VAR, backends, backends_from, new_headless};
pub use operator::{
    Context, Input, OperatorFactory, Operator, Params, OpResult, NodeTexture, NodeTextureArray, create_default, factory,
    factories, wgpu_format,
};
pub use fullscreen::{FullscreenOperator, FullscreenPipeline, Fullscreen, Uniforms, header};

/// Re-exported for [`operator!`]: crates that declare operators do not depend on it.
#[doc(hidden)]
pub use inventory;

pub use compute::ComputePipeline;
pub use gpu_state::{GpuState, DEPTH_FORMAT, DepthBuffer, HistoryTexture};
pub use bindings::{Binding, BindingKind};
pub use expressions::ExpressionError;
use operators::channels_table::TableData;
pub use render3d::{Camera, Target3d, Render3dConfig, Draw, VertexLayout, Mat4, ScenePass, Render3dPipeline, identity, multiply};

use operator::Resources;
pub use gpu_timing::{TimedFrame, GpuTimer, FrameTimings, timing_features};

/// Engine error (rendering an invalid shader is not one: see [`Engine::error`]).
/// The messages are texts of the interface: they come from the translation table.
#[derive(Debug)]
pub enum EngineError {
    Graph(GraphError),
    Adapter(String),
    Device(String),
    NoTexture(NodeId),
    Read(String),
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::Graph(e) => projekt_i18n::t!("engine.error.graph", e = e),
            Self::Adapter(e) => projekt_i18n::t!("engine.error.adapter", e = e),
            Self::Device(e) => projekt_i18n::t!("engine.error.device", e = e),
            Self::NoTexture(node) => projekt_i18n::t!("engine.error.no_texture", node = format!("{node:?}")),
            Self::Read(e) => projekt_i18n::t!("engine.error.read", e = e),
        };
        f.write_str(&text)
    }
}

impl std::error::Error for EngineError {}

impl From<GraphError> for EngineError {
    fn from(e: GraphError) -> Self {
        Self::Graph(e)
    }
}

/// Steps of the walk of a frame in [`Engine::evaluate`]: a node is started (its bound parameter
/// sources first), then resolved (its bound parameters are known, its needed inputs are started),
/// then evaluated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Start,
    Resolve,
    Evaluate,
}

/// What an evaluation did.
#[derive(Debug, Clone, Default)]
pub struct EvalReport {
    /// Nodes recomputed during this evaluation, in execution order.
    pub recomputed: Vec<NodeId>,
    /// Nodes evaluated but reused as they were.
    pub reused: Vec<NodeId>,
}

struct NodeState {
    kind: String,
    /// Operator instance owned by the node (`None` if there is no operator for this kind).
    operator: Option<Box<dyn Operator>>,
    evaluated: bool,
    signature: u64,
    time: f32,
    /// Incremented on each new result: dependents use it to detect a change.
    version: u64,
    /// Resolved resolution and format of the output (Texture nodes).
    spec: Option<TextureOutput>,
    texture: Option<NodeTexture>,
    /// Textures of the operator's secondary outputs, by port (see [`Operator::secondary_textures`]).
    extras: BTreeMap<String, NodeTexture>,
    /// The texture holds a produced image (otherwise it is cleared at the end of the evaluation).
    image_valid: bool,
    /// Named channels produced (a single `value` channel for `value.lfo`).
    channels: Vec<(String, f32)>,
    /// Table of a `channels.table` node, read by the expressions (see [`Operator::table`]).
    table: Option<Rc<TableData>>,
    /// Geometry produced (Geometry nodes), shared with downstream nodes.
    geometry: Option<Rc<Geometry>>,
    /// Node whose texture is relayed ([`OpResult::Relay`]).
    source: Option<NodeId>,
    error: Option<String>,
    /// Information text from the operator (accelerator, resolution, frame rate...).
    info: Option<String>,
    /// Non-blocking warning (channel of a binding not found...).
    warning: Option<String>,
    /// Level captured before gain (see [`Operator::captured_level`]).
    captured_level: Option<f32>,
    /// Current values of the parameters bound to a channel.
    resolved: BTreeMap<String, ParamValue>,
    duration: Option<Duration>,
    /// Time step (`Context::dt`) passed to the last computation.
    dt: f32,
    /// Last GPU time measured for the node, at its last measured recomputation (timestamp
    /// queries), see [`Engine::gpu_cost`]. Cleared when the node is no longer evaluated.
    gpu: Option<Duration>,
    /// Set when the last evaluation ran out of GPU memory: the node is not evaluated again until
    /// its signature or the memory epoch changes (see [`OutOfMemory`]).
    out_of_memory: Option<OutOfMemory>,
    /// The last evaluation left the moving preview undrawn (nobody looked at it, see
    /// [`Operator::animated_preview`]): it is drawn as soon as someone does, even at the same instant.
    preview_stale: bool,
    /// Graph revision of the last evaluation that walked the node, see [`Engine::up_to_date`].
    revision: u64,
}

/// A node whose evaluation ran out of GPU memory. It stays in error (and is not evaluated
/// again, so no allocation is retried every frame) until its inputs or parameters change
/// (`signature`), or until a node is removed from the graph (`epoch`): the textures of removed
/// nodes are pooled, not freed, so this is one new attempt, not a guarantee of free memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OutOfMemory {
    signature: u64,
    epoch: u64,
}

/// Operator instance of a kind, prepared on `device` (`None` if there is no operator for it).
fn new_operator(kind: &str, device: &wgpu::Device) -> Option<Box<dyn Operator>> {
    factory(kind).map(|f| {
        let mut op = (f.create)();
        op.prepare(device);
        op
    })
}

/// Nodes that have one of their Texture outputs linked to a node of `order` (the nodes this
/// frame may evaluate): their image is read. A link to a component boundary counts too.
fn texture_sources(graph: &Graph, order: &[NodeId]) -> HashSet<NodeId> {
    let running: HashSet<NodeId> = order.iter().copied().collect();
    graph
        .links()
        .filter(|l| running.contains(&l.to.node) || graph.is_structural(l.to.node))
        .filter(|l| {
            graph
                .node(l.from.node)
                .and_then(|n| registry().get(&n.kind))
                .and_then(|k| k.output(&l.from.port))
                .is_some_and(|p| p.type_ == projekt_graph::PortType::Texture)
        })
        .map(|l| l.from.node)
        .collect()
}

/// True while the node is in error for GPU memory and nothing has changed since (see
/// [`OutOfMemory`]): it must not be evaluated again.
fn blocked_by_memory(state: &NodeState, signature: u64, epoch: u64) -> bool {
    state.out_of_memory == Some(OutOfMemory { signature, epoch })
}

/// Node state after an evaluation of `id` that ran out of GPU memory (`error`, captured by the
/// node's OOM scope): the texture is released, and the operator is replaced by a fresh instance,
/// because its half-created resources (a video's planes, for example) would fail on every frame.
/// The node is in error until it changes, see [`OutOfMemory`].
fn fail_out_of_memory(state: &mut NodeState, device: &wgpu::Device, id: NodeId, error: &wgpu::Error, mark: OutOfMemory) {
    log::warn!("node {} ({}) ran out of GPU memory: {error}", id.0, state.kind);
    // Dropped rather than pooled: the texture may be invalid, and a released one is what frees memory.
    state.texture = None;
    state.extras.clear();
    state.image_valid = false;
    state.channels.clear();
    state.geometry = None;
    state.source = None;
    state.info = None;
    state.captured_level = None;
    state.operator = new_operator(&state.kind, device);
    state.error = Some(projekt_i18n::t!("engine.error.out_of_memory"));
    state.out_of_memory = Some(mark);
}

impl NodeState {
    fn new(kind: &str, device: &wgpu::Device) -> Self {
        let operator = new_operator(kind, device);
        Self {
            kind: kind.to_string(),
            operator,
            evaluated: false,
            signature: 0,
            time: 0.0,
            version: 0,
            spec: None,
            texture: None,
            extras: BTreeMap::new(),
            image_valid: false,
            channels: Vec::new(),
            table: None,
            geometry: None,
            source: None,
            error: None,
            info: None,
            warning: None,
            captured_level: None,
            resolved: BTreeMap::new(),
            duration: None,
            dt: 0.0,
            gpu: None,
            out_of_memory: None,
            preview_stale: false,
            revision: 0,
        }
    }
}

/// GPU memory held by one node (see [`Engine::gpu_memory`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeMemory {
    pub node: NodeId,
    /// Estimated bytes.
    pub bytes: u64,
}

/// Estimate of the GPU memory held by the engine (see [`Engine::gpu_memory`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GpuMemory {
    /// Nodes holding memory, from the most to the least (ties by id).
    pub nodes: Vec<NodeMemory>,
    /// Bytes of the free textures kept in the pool for reuse (owned by no node).
    pub pool: u64,
}

impl GpuMemory {
    /// Total estimate: the nodes and the pool.
    pub fn total(&self) -> u64 {
        self.pool + self.nodes.iter().map(|n| n.bytes).sum::<u64>()
    }
}

/// Bytes per pixel of a node texture format.
pub fn bytes_per_pixel(format: TextureFormat) -> u64 {
    match format {
        TextureFormat::Rgba16Float => 8,
        TextureFormat::Rgba8 => 4,
    }
}

/// Bytes of a texture of this size, without mip levels, with `samples` samples per pixel.
/// `bytes_per_pixel` is the size of one pixel (all the components of the format).
pub fn texture_bytes(width: u32, height: u32, samples: u32, bytes_per_pixel: u64) -> u64 {
    u64::from(width) * u64::from(height) * u64::from(samples) * bytes_per_pixel
}

/// Bytes of a node texture (its format and its size).
fn texture_bytes_of(t: &NodeTexture) -> u64 {
    texture_bytes(t.width, t.height, 1, bytes_per_pixel(t.format))
}

/// Texture pool key: resolution and format.
type PoolKey = (u32, u32, TextureFormat);

/// Usages of a node texture: shader read, render target, copy. `STORAGE_BINDING` is only
/// added if wgpu guarantees storage writes for this format (`guaranteed_format_features`
/// table, valid on any device): otherwise creation would fail.
pub(crate) fn node_usages(format: TextureFormat) -> wgpu::TextureUsages {
    let base = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
    let storage = wgpu_format(format)
        .guaranteed_format_features(wgpu::Features::empty())
        .allowed_usages
        .contains(wgpu::TextureUsages::STORAGE_BINDING);
    if storage { base | wgpu::TextureUsages::STORAGE_BINDING } else { base }
}

/// Creates a node texture (render target, readable by shaders and copyable).
pub(crate) fn create_texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: TextureFormat,
    label: &str,
) -> NodeTexture {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu_format(format),
        usage: node_usages(format),
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    NodeTexture { texture, view, width: width.max(1), height: height.max(1), format }
}

/// Creates a texture array (see [`NodeTextureArray`]): one array view and one view per layer.
pub(crate) fn create_texture_array(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    layers: u32,
    format: TextureFormat,
    label: &str,
) -> NodeTextureArray {
    let (width, height, layers) = (width.max(1), height.max(1), layers.max(1));
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: layers },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu_format(format),
        usage: node_usages(format),
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let layer_views = (0..layers)
        .map(|layer| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: layer,
                array_layer_count: Some(1),
                ..Default::default()
            })
        })
        .collect();
    NodeTextureArray { texture, view, layers: layer_views, width, height, format }
}

/// Texture of an evaluated node, following relays back to the source.
fn texture_of(states: &BTreeMap<NodeId, NodeState>, node: NodeId) -> Option<&NodeTexture> {
    let state = states.get(&node)?;
    match state.source {
        Some(s) => texture_of(states, s),
        None => state.texture.as_ref().filter(|_| state.evaluated),
    }
}

/// Rendering engine: owns (or shares) a wgpu device and the evaluation state.
pub struct Engine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// Forced project resolution (instead of the graph's), see [`Engine::set_resolution`].
    forced_resolution: Option<[u32; 2]>,
    /// Project resolution of the last evaluation.
    resolution: [u32; 2],
    pool: HashMap<PoolKey, Vec<NodeTexture>>,
    created_textures: usize,
    states: BTreeMap<NodeId, NodeState>,
    /// Counts the removals of textured nodes from the graph (see [`OutOfMemory`]): a node that ran
    /// out of memory is evaluated again after one, once.
    memory_epoch: u64,
    resources: Resources,
    /// Folder of the project file: base for relative paths (images, videos).
    project_folder: Option<PathBuf>,
    /// Ableton state read by the `ableton.*` nodes (`None`: neutral values).
    ableton: Option<LinkSnapshot>,
    /// True since the last [`Engine::set_ableton`]: time-dependent nodes are recomputed even
    /// if the time did not change.
    ableton_changed: bool,
    /// GPU timestamp queries (`None`: the device lacks `TIMESTAMP_QUERY`).
    timer: Option<GpuTimer>,
    /// Last GPU measurements read back (nodes, previews), see [`GpuTimes`].
    gpu: GpuTimes,
    /// Instants of the last output frames that were actually new (see [`Engine::output_frame_rate`]).
    output_frames: std::collections::VecDeque<Instant>,
    /// CPU cost of the last evaluations, see [`Engine::cpu_costs`].
    cpu: cpu_timing::CpuHistory,
    /// Values that replace the graph's during a fade (see [`Engine::set_param_overrides`]).
    overrides: cues::ParamOverrides,
    /// Compiled expressions of the parameters and their last values.
    expressions: expressions::Expressions,
}

/// Last GPU measurements read back. Nodes and the preview reduction are measured on separate
/// encoders: the two values may come from different frames.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct GpuTimes {
    /// GPU time of the nodes of the last frame in which at least one node was recomputed.
    nodes: Option<Duration>,
    /// GPU time of the last measured preview reduction.
    previews: Option<Duration>,
    /// True if the last node frame read back recomputed at least one node (`nodes` is its
    /// cost); false if it reused everything or if none has been read back yet.
    current: bool,
}

impl GpuTimes {
    fn integrate(&mut self, m: &FrameTimings) {
        if m.previews {
            self.previews = Some(m.total);
        } else if m.nodes.is_empty() {
            // Frame entirely reused: nothing measured, keep the last value.
            self.current = false;
        } else {
            self.nodes = Some(m.total);
            self.current = true;
        }
    }

    /// Nodes and previews combined, `None` as long as nothing has been measured.
    fn image(&self) -> Option<Duration> {
        match (self.nodes, self.previews) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or_default() + b.unwrap_or_default()),
        }
    }
}

impl Engine {
    /// Engine on a device and queue provided by the caller (shared with the UI).
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        gpu_errors::install_error_handler(&device);
        let resources = Resources::new(&device);
        let timer = GpuTimer::new(&device, &queue);
        Self {
            device,
            queue,
            forced_resolution: None,
            resolution: projekt_graph::resolution::DEFAULT_PROJECT_RESOLUTION,
            pool: HashMap::new(),
            created_textures: 0,
            states: BTreeMap::new(),
            memory_epoch: 0,
            resources,
            project_folder: None,
            ableton: None,
            ableton_changed: false,
            timer,
            gpu: GpuTimes::default(),
            output_frames: std::collections::VecDeque::new(),
            cpu: Default::default(),
            overrides: cues::ParamOverrides::new(),
            expressions: Default::default(),
        }
    }

    /// Standalone engine with its own adapter (tests, offline export), created by
    /// [`new_headless`]: same backend as the CLI (`PROJEKT_BACKEND`).
    pub fn new_headless() -> Result<Self, EngineError> {
        let h = new_headless()?;
        Ok(Self::new(h.device, h.queue))
    }

    /// New engine on the same device for a document that replaces the current one: clean node
    /// states, `folder` as project folder from the start (not only at the next frame of the UI,
    /// which does not run while its window is hidden) and the last Ableton state, which
    /// belongs to the application and not to the document.
    pub fn fresh_for_project(&self, folder: Option<&Path>) -> Self {
        let mut engine = Self::new(self.device.clone(), self.queue.clone());
        engine.set_project_folder(folder);
        if self.ableton.is_some() {
            engine.set_ableton(self.ableton.clone());
        }
        engine
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Project resolution used by the last evaluation (the graph's, or the one forced by
    /// [`Engine::set_resolution`]).
    pub fn resolution(&self) -> (u32, u32) {
        (self.resolution[0], self.resolution[1])
    }

    /// Forces the project resolution, instead of the graph's (tests, export). Nodes whose
    /// resolution depends on it are recomputed at the next evaluation.
    pub fn set_resolution(&mut self, width: u32, height: u32) {
        let r = [width.max(1), height.max(1)];
        self.forced_resolution = Some(r);
        self.resolution = r;
    }

    /// Goes back to the project resolution carried by the graph.
    pub fn graph_resolution(&mut self) {
        self.forced_resolution = None;
    }

    /// Folder of the project file: relative paths of image and video nodes are read from it.
    /// Nodes are recomputed if the folder changes.
    pub fn set_project_folder(&mut self, folder: Option<&Path>) {
        if self.project_folder.as_deref() != folder {
            self.project_folder = folder.map(Path::to_path_buf);
        }
    }

    pub fn project_folder(&self) -> Option<&Path> {
        self.project_folder.as_deref()
    }

    /// Information displayable on the node (accelerator, resolution, frame rate of a video...).
    pub fn info(&self, node: NodeId) -> Option<&str> {
        self.states.get(&node)?.info.as_deref()
    }

    /// Number of node textures created so far (to check reuse).
    pub fn created_textures(&self) -> usize {
        self.created_textures
    }

    /// Free textures in the pool (all resolutions and formats combined).
    pub fn free_textures(&self) -> usize {
        self.pool.values().map(Vec::len).sum()
    }

    /// Output texture of a node, following relays (`output.screen`) back to the source.
    fn node_texture(&self, node: NodeId) -> Option<&NodeTexture> {
        texture_of(&self.states, node)
    }

    /// Texture of a secondary output of a node (e.g. the "motion" output of `texture.video`),
    /// if the operator produced one; for the primary output, it is the node's texture.
    pub fn port_texture(&self, node: NodeId, port: &str) -> Option<&NodeTexture> {
        let state = self.states.get(&node)?;
        if let Some(t) = state.extras.get(port) {
            return Some(t);
        }
        // A secondary output the operator has not (yet) produced has no texture: it must not
        // fall back to the primary image.
        let primary = registry().get(&state.kind).and_then(|d| d.outputs.first()).is_none_or(|p| p.name == port);
        if primary { self.node_texture(node) } else { None }
    }

    pub fn texture_view(&self, node: NodeId) -> Option<&wgpu::TextureView> {
        self.node_texture(node).map(|t| &t.view)
    }

    pub fn texture(&self, node: NodeId) -> Option<&wgpu::Texture> {
        self.node_texture(node).map(|t| &t.texture)
    }

    /// Size (width, height) of a node's texture.
    pub fn size(&self, node: NodeId) -> Option<(u32, u32)> {
        self.node_texture(node).map(|t| (t.width, t.height))
    }

    /// Format of a node's texture.
    pub fn format(&self, node: NodeId) -> Option<TextureFormat> {
        self.node_texture(node).map(|t| t.format)
    }

    /// Last error of the node (shader compilation, missing input...), or `None`.
    pub fn error(&self, node: NodeId) -> Option<&str> {
        self.states.get(&node)?.error.as_deref()
    }

    /// Error-free nodes whose operator is still waiting for external data (first frame of a
    /// video, see [`operator::Operator::ready`]).
    pub fn awaiting_data(&self) -> Vec<NodeId> {
        self.states
            .iter()
            .filter(|(_, e)| e.error.is_none() && e.operator.as_ref().is_some_and(|o| !o.ready()))
            .map(|(id, _)| *id)
            .collect()
    }

    /// True once the node has been computed.
    pub fn evaluated(&self, node: NodeId) -> bool {
        self.states.get(&node).is_some_and(|e| e.evaluated)
    }

    /// True if an evaluation has walked the node (computed or reused it) since the last change
    /// of `graph`: its error and warning describe the current graph.
    pub fn up_to_date(&self, graph: &Graph, node: NodeId) -> bool {
        self.states.get(&node).is_some_and(|e| e.evaluated && e.revision == graph.revision())
    }

    /// Non-blocking warning of the node (channel of a binding not found: the parameter then
    /// keeps its base value), or `None`.
    pub fn warning(&self, node: NodeId) -> Option<&str> {
        self.states.get(&node)?.warning.as_deref()
    }

    /// RMS level captured before gain by an audio analysis node: `None` if the node is not
    /// capturing from an open device (file source, missing input or input still opening).
    pub fn captured_level(&self, node: NodeId) -> Option<f32> {
        self.states.get(&node)?.captured_level
    }

    /// Error of the expression of the key `key` of a node at its last computation: the parameter
    /// then keeps its entered value (it is also part of [`Engine::warning`]).
    pub fn expression_error(&self, node: NodeId, key: &str) -> Option<&ExpressionError> {
        self.expressions.error(node, key)
    }

    /// Current value of a parameter bound to a channel or computed by an expression, as the last computation used it
    /// (`None` if the parameter is not driven, its channel is missing or its expression failed).
    pub fn bound_value(&self, node: NodeId, param: &str) -> Option<&ParamValue> {
        self.states.get(&node)?.resolved.get(param)
    }

    /// CPU cost of the last [`CPU_WINDOW`] evaluations: whole evaluation and per node.
    pub fn cpu_costs(&self) -> CpuCosts {
        self.cpu.costs()
    }

    /// CPU duration of the node's last recomputation (encoding and submission).
    pub fn compute_time(&self, node: NodeId) -> Option<Duration> {
        self.states.get(&node)?.duration
    }

    /// Time step passed to the node's last computation: the time elapsed since its previous
    /// computation (see [`Context::dt`]).
    pub fn dt(&self, node: NodeId) -> Option<f32> {
        self.states.get(&node).map(|e| e.dt)
    }

    /// True if GPU times are measured (the device has `TIMESTAMP_QUERY`).
    pub fn gpu_timing_available(&self) -> bool {
        self.timer.is_some()
    }

    /// Description of the GPU measurement mode (for the UI and the MCP).
    pub fn gpu_timing_mode(&self) -> String {
        self.timer.as_ref().map_or_else(|| projekt_i18n::t!("engine.gpu_timing.unavailable"), GpuTimer::mode)
    }

    /// True when the GPU measurement is in the fallback mode (each marker is an empty compute pass).
    pub fn gpu_timing_uses_passes(&self) -> bool {
        self.timer.as_ref().is_some_and(GpuTimer::uses_passes)
    }

    /// GPU readbacks that failed since launch (measurement continues on the freed buffers).
    pub fn gpu_timing_failures(&self) -> u32 {
        self.timer.as_ref().map_or(0, GpuTimer::failures)
    }

    /// GPU time of the recomputed nodes of the last frame that recomputed any, and the last
    /// preview reduction (read back one to two frames later). A frame that is entirely reused
    /// does not change the value. egui presentation is not counted.
    pub fn gpu_frame(&self) -> Option<Duration> {
        self.gpu.image()
    }

    /// True if [`Engine::gpu_frame`] comes from the last measured frame: false when that frame
    /// was entirely reused (pause, static scene), in which case the displayed value is an old
    /// measurement.
    pub fn gpu_frame_current(&self) -> bool {
        self.gpu.current
    }

    /// Starts the GPU measurement of the preview reduction on its own encoder.
    pub fn begin_preview_timing(&mut self, encoder: &mut wgpu::CommandEncoder) -> Option<gpu_timing::TimedFrame> {
        self.timer.as_mut().and_then(|m| m.begin_previews(encoder))
    }

    /// Finishes encoding the preview measurement (before `finish()`).
    pub fn end_preview_timing(&mut self, image: &gpu_timing::TimedFrame, encoder: &mut wgpu::CommandEncoder) {
        if let Some(m) = self.timer.as_mut() {
            m.end_previews(image, encoder);
            m.finish(image, encoder);
        }
    }

    /// Requests the readback of the preview measurement (after `submit`).
    pub fn submitted_preview_timing(&mut self, image: gpu_timing::TimedFrame) {
        if let Some(m) = self.timer.as_mut() {
            m.after_submission(image);
        }
    }

    /// Actual output frame rate (frames per second): number of new frames produced by the
    /// `output.screen` nodes during the last second. Distinct from the UI frame rate: an
    /// output that does not change produces no new frame.
    pub fn output_frame_rate(&self) -> f32 {
        let now = Instant::now();
        self.output_frames.iter().filter(|t| now.duration_since(**t) < Duration::from_secs(1)).count() as f32
    }

    /// Last GPU time measured for a node (updated at each measured recomputation of the node;
    /// cleared when the node is no longer evaluated).
    pub fn gpu_cost(&self, node: NodeId) -> Option<Duration> {
        self.states.get(&node)?.gpu
    }

    /// Measured GPU costs of all nodes, from heaviest to lightest.
    pub fn gpu_costs(&self) -> Vec<(NodeId, Duration)> {
        let mut v: Vec<(NodeId, Duration)> = self.states.iter().filter_map(|(id, e)| Some((*id, e.gpu?))).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }

    /// Estimate of the GPU memory held by the engine for its textures: the output and secondary
    /// textures of each node, the memory its operator reports ([`Operator::gpu_bytes`]), and the
    /// free textures of the pool. Buffers (geometry, splat sorting) are not counted.
    pub fn gpu_memory(&self) -> GpuMemory {
        let mut nodes: Vec<NodeMemory> = self
            .states
            .iter()
            .filter_map(|(id, state)| {
                let textures = state.texture.iter().chain(state.extras.values()).map(texture_bytes_of).sum::<u64>();
                let operator = state.operator.as_ref().map_or(0, |o| o.gpu_bytes());
                let bytes = textures + operator;
                (bytes > 0).then_some(NodeMemory { node: *id, bytes })
            })
            .collect();
        nodes.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.node.cmp(&b.node)));
        let pool = self.pool.values().flatten().map(texture_bytes_of).sum();
        GpuMemory { nodes, pool }
    }

    /// Reads back finished GPU measurements without waiting and stores them in the node states.
    pub fn collect_gpu(&mut self) {
        let Some(timer) = self.timer.as_mut() else { return };
        let measurements = timer.collect(&self.device);
        self.store_gpu_measurements(measurements);
    }

    /// Stores measurements read back: frame and preview totals, time of each node.
    fn store_gpu_measurements(&mut self, measurements: Vec<FrameTimings>) {
        for m in measurements {
            self.gpu.integrate(&m);
            for (id, d) in m.nodes {
                if let Some(e) = self.states.get_mut(&id) {
                    e.gpu = Some(d);
                }
            }
        }
    }

    /// Scalar value of a Value node (e.g. `value.lfo`): the node's first channel.
    pub fn value(&self, node: NodeId) -> Option<f32> {
        self.channels(node).first().map(|(_, v)| *v)
    }

    /// Geometry produced by a Geometry node (`None` if it has not produced any yet).
    pub fn geometry(&self, node: NodeId) -> Option<&Rc<Geometry>> {
        self.states.get(&node)?.geometry.as_ref()
    }

    /// Named channels of a Channels node (empty if the node produces none or is not evaluated).
    pub fn channels(&self, node: NodeId) -> &[(String, f32)] {
        self.states.get(&node).map_or(&[], |e| e.channels.as_slice())
    }

    fn take_texture(&mut self, s: TextureOutput) -> NodeTexture {
        if let Some(t) = self.pool.get_mut(&(s.width, s.height, s.format)).and_then(Vec::pop) {
            return t;
        }
        self.created_textures += 1;
        create_texture(&self.device, s.width, s.height, s.format, "projekt.node")
    }

    fn return_texture(&mut self, t: NodeTexture) {
        self.pool.entry((t.width, t.height, t.format)).or_default().push(t);
    }

    /// Provides the Ableton state for the next frame (`None`: the `ableton.*` nodes return
    /// neutral values). The application refreshes it every frame; headless mode and tests
    /// inject a simulated state (see `LinkState::apply`).
    pub fn set_ableton(&mut self, state: Option<LinkSnapshot>) {
        self.ableton = state;
        self.ableton_changed = true;
    }

    /// Sends a command to the operator of an already evaluated node (`play`, `pause`, `seek`
    /// for `audio.player`, with the value in seconds). This is the API for the UI and the MCP.
    pub fn command(&mut self, node: NodeId, name: &str, value: f32) -> Result<(), String> {
        let op = self.states.get_mut(&node).and_then(|e| e.operator.as_mut());
        op.ok_or_else(|| projekt_i18n::t!("engine.error.node_not_evaluated"))?.command(name, value)
    }

    /// Values used in place of the graph's for the next frames, by node then parameter: the
    /// in-between values of a fade between presets (see [`cues::CuePlayer::tick`]). A parameter
    /// bound to a channel keeps following its channel. Empty: the graph's values. Only the nodes
    /// listed are touched, without copying the graph.
    pub fn set_param_overrides(&mut self, overrides: &cues::ParamOverrides) {
        if self.overrides != *overrides {
            self.overrides.clone_from(overrides);
        }
    }

    /// State of the cue list for the next frames, read by the `channels.cue` nodes.
    pub fn set_cue_status(&mut self, status: cues::CueStatus) {
        self.resources.cue_status = status;
    }

    /// Cue triggers asked by the `channels.cue` nodes since the last call, in order. The caller
    /// plays them (see [`cues::CuePlayer::trigger`]).
    pub fn take_cue_requests(&mut self) -> Vec<cues::CueAction> {
        std::mem::take(&mut self.resources.cue_requests)
    }

    /// Offline rendering (video export, see `docs/export-video.md`): the players follow the
    /// project time instead of the wall clock and open no audio output.
    pub fn set_offline(&mut self, offline: bool) {
        self.resources.offline = offline;
    }

    /// Results computed in the render order even outside offline rendering: a snapshot, whose
    /// frames must not depend on the timing of a background computation (see [`Context::synchronous`]).
    pub fn set_synchronous(&mut self, synchronous: bool) {
        self.resources.synchronous = synchronous;
    }

    /// Where the depth model of this engine comes from, instead of the provider of the process
    /// ([`depth_model::set_provider`]).
    pub fn set_depth_provider(&mut self, provider: depth_model::Provider) {
        self.resources.depth_provider = Some(provider);
    }

    /// Instant of the project time 0 in offline rendering (base of [`Context::now`]): the
    /// simulated Ableton transport of an export is dated from it.
    pub fn offline_origin(&self) -> Instant {
        self.resources.origin
    }

    /// Provides the keyboard and mouse state for the next frames (the default is empty: no key,
    /// no pointer). The application fills it every frame; tests inject simulated events.
    pub fn set_input(&mut self, input: InputFrame) {
        self.resources.input = input;
    }

    /// Last Ableton state provided, if any.
    pub fn ableton(&self) -> Option<&LinkSnapshot> {
        self.ableton.as_ref()
    }

    /// Evaluates the nodes needed by `outputs` at instant `time` (seconds).
    pub fn evaluate(&mut self, graph: &Graph, time: f32, outputs: &[NodeId]) -> Result<EvalReport, EngineError> {
        let cpu_start = Instant::now();
        // Flattened view: the copies of the replicators are nodes like the others (memorized per
        // revision; a graph without a replicator is its own view, at no cost).
        let graph = graph.expanded();
        // Validation (cycles, unknown nodes) and the nodes that may run: the frame walks a subset.
        let order = graph.evaluation_order(outputs)?;
        let project = self.forced_resolution.unwrap_or(graph.resolution());
        self.resolution = project;
        let ableton_changed = std::mem::take(&mut self.ableton_changed);

        // Nodes gone from the graph (or changed kind): their texture goes back to the pool, and a
        // removal gives the nodes that ran out of GPU memory one new attempt (see `OutOfMemory`).
        let to_remove: Vec<NodeId> = self
            .states
            .iter()
            .filter(|(id, e)| graph.node(**id).is_none_or(|n| n.kind != e.kind))
            .map(|(id, _)| *id)
            .collect();
        for id in to_remove {
            self.expressions.forget(id);
            if let Some(e) = self.states.remove(&id)
                && let Some(t) = e.texture
            {
                self.return_texture(t);
                self.memory_epoch += 1;
            }
        }

        // Nodes of the order not yet processed during this frame (see `Context::previous_texture`).
        let mut pending: HashSet<NodeId> = order.iter().copied().collect();
        let mut report = EvalReport::default();
        let mut cpu_nodes = self.cpu.frame_list();
        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("projekt.frame") });
        // The previous frame is submitted: the cached pass resources can be written again.
        self.resources.passes.begin_frame(|id| self.states.contains_key(&id));
        self.collect_gpu();
        // GPU measurement started at the first recomputed node only: a frame that is entirely
        // reused places no marker and submits nothing.
        let mut frame_timing = None;
        let mut timing_started = false;

        // The frame is walked from the outputs (see `Stage`): a node is evaluated once the nodes it
        // reads are done, and only the inputs its operator needs are walked (`Operator::needed_inputs`).
        // A node reached only through an input left out is not evaluated, and keeps its state.
        let mut stack: Vec<(NodeId, Stage)> =
            outputs.iter().rev().filter(|s| !graph.is_structural(**s)).map(|s| (*s, Stage::Start)).collect();
        let mut started: HashSet<NodeId> = HashSet::new();
        let mut walked: HashSet<NodeId> = HashSet::new();
        let mut resolutions: HashMap<NodeId, (BTreeMap<String, ParamValue>, Option<String>)> = HashMap::new();
        // Nodes whose Texture outputs are linked, computed at the first moving preview met.
        let mut texture_read: Option<HashSet<NodeId>> = None;
        while let Some((id, stage)) = stack.pop() {
            match stage {
                Stage::Start => {
                    // Bound parameters are read from their sources: those come first.
                    if started.insert(id)
                        && let Some(node) = graph.node(id)
                    {
                        stack.push((id, Stage::Resolve));
                        stack.extend(node.bindings.values().map(|l| (l.source, Stage::Start)));
                        let cited = node.expressions.values().flat_map(|e| e.source_ids());
                        stack.extend(cited.filter(|s| graph.node(*s).is_some()).map(|s| (s, Stage::Start)));
                    }
                    continue;
                }
                Stage::Resolve => {
                    let Some(node) = graph.node(id) else { continue };
                    let def = registry().get(&node.kind);
                    // Bound parameters: value of the source channel (scale, offset, range), otherwise base.
                    // The sources are done, so their channels are those of this frame.
                    // A fade between presets gives its in-between values first; bindings override them.
                    let mut resolved: BTreeMap<String, ParamValue> = self.overrides.get(&id).cloned().unwrap_or_default();
                    let mut warnings: Vec<String> = Vec::new();
                    // Keys are the parameters, or `param.r`... for one component. Components come after the
                    // whole parameter in key order, so they override it, whatever drives each key.
                    self.expressions.prune(node);
                    let mut drivers: Vec<(&String, Driver<'_>)> = node.bindings.iter().map(|(k, l)| (k, Driver::Binding(l))).collect();
                    if !node.expressions.is_empty() {
                        drivers.extend(node.expressions.iter().map(|(k, e)| (k, Driver::Expression(e))));
                        drivers.sort_by_key(|(k, _)| *k);
                    }
                    let frame = expressions::Frame { time, ableton: self.ableton.as_ref(), ableton_changed };
                    for (key, driver) in drivers {
                        let (param, component) = match driver {
                            Driver::Binding(_) => projekt_graph::split_binding_key(key),
                            Driver::Expression(_) => projekt_graph::split_expression_key(key),
                        };
                        let pd = def.and_then(|k| k.param(param));
                        let Some(base) = node.params.get(param).cloned().or_else(|| pd.map(|p| p.default.clone())) else {
                            continue;
                        };
                        let l = match driver {
                            Driver::Binding(l) => l,
                            Driver::Expression(e) => {
                                // During a fade between presets, the entered value is the in-between one.
                                let entered = self.overrides.get(&id).and_then(|o| o.get(param)).unwrap_or(&base);
                                match self.expressions.value(graph, id, key, e, entered, pd, &mut self.states, frame) {
                                    Ok(expressions::Computed::Whole(v)) => {
                                        resolved.insert(param.to_string(), v);
                                    }
                                    Ok(expressions::Computed::Component(i, x)) => {
                                        let v = resolved.entry(param.to_string()).or_insert(base);
                                        match v {
                                            ParamValue::Color(c) => c[i] = x,
                                            ParamValue::Vec2(c) => c[i] = x,
                                            ParamValue::Vec3(c) => c[i] = x,
                                            _ => {}
                                        }
                                    }
                                    Err(e) => warnings.push(projekt_i18n::t!("engine.expression.failed", param = key, message = e)),
                                }
                                continue;
                            }
                        };
                        let channel = self
                            .states
                            .get(&l.source)
                            .and_then(|e| e.channels.iter().find(|(n, _)| *n == l.channel))
                            .map(|(_, v)| *v);
                        match channel {
                            Some(v) => match (component, &base) {
                                (Some(i), ParamValue::Color(c)) => {
                                    let mut color = match resolved.get(param) {
                                        Some(ParamValue::Color(done)) => *done,
                                        _ => *c,
                                    };
                                    color[i] = finite(l.apply(v));
                                    resolved.insert(param.to_string(), ParamValue::Color(color));
                                }
                                (None, _) => {
                                    resolved.insert(param.to_string(), bound_value(&base, l.apply(v), pd));
                                }
                                (Some(_), _) => {}
                            },
                            None => warnings.push(projekt_i18n::t!(
                                "engine.error.channel_not_found",
                                param = param,
                                channel = l.channel,
                                node = l.source.0
                            )),
                        }
                    }
                    let warning = (!warnings.is_empty()).then(|| warnings.join(" ; "));
                    let state = self.states.entry(id).or_insert_with(|| NodeState::new(&node.kind, &self.device));
                    let params = Params::new(node, def).with_resolved(&resolved).with_node_hash(graph.params_hash(id));
                    let needed = state.operator.as_ref().and_then(|op| op.needed_inputs(&params));
                    let ports = graph.effective_input_ports(id);
                    resolutions.insert(id, (resolved, warning));
                    stack.push((id, Stage::Evaluate));
                    // Keys are the ports of this node (`input_0`...), values the sources.
                    stack.extend(
                        ports
                            .iter()
                            .filter(|(port, _)| needed.as_ref().is_none_or(|n| n.contains(port)))
                            .map(|(_, src)| (src.node, Stage::Start)),
                    );
                    continue;
                }
                Stage::Evaluate => {}
            }
            pending.remove(&id);
            walked.insert(id);
            let node = graph.node(id).expect("node from the topological order");
            let def = registry().get(&node.kind);
            let (resolved, warning) = resolutions.remove(&id).expect("resolved before its evaluation");
            // Memorized by the graph: the parameters are not hashed again on every frame.
            let params_hash = graph.params_hash(id);
            let params = Params::new(node, def).with_resolved(&resolved).with_node_hash(params_hash);
            // Inputs of the flattened graph: component ports are traversed, without copying.
            let ports: BTreeMap<String, projekt_graph::PortRef> = graph.effective_input_ports(id);
            let links: BTreeMap<String, NodeId> = ports.iter().map(|(k, p)| (k.clone(), p.node)).collect();
            let spec = graph.resolve_texture_output(id, project, |a| self.states.get(&a).and_then(|e| e.spec));

            // Signature: kind, parameters, incoming links, version of each upstream node, output.
            let mut h = DefaultHasher::new();
            node.kind.hash(&mut h);
            params_hash.hash(&mut h);
            projekt_graph::hash_param_map(&resolved, &mut h);
            for l in node.bindings.values() {
                self.states.get(&l.source).map_or(0, |e| e.version).hash(&mut h);
            }
            for (port, src) in &ports {
                port.hash(&mut h);
                src.hash(&mut h);
                self.states.get(&src.node).map_or(0, |e| e.version).hash(&mut h);
            }
            spec.hash(&mut h);
            self.project_folder.hash(&mut h);

            let mut state = match self.states.remove(&id) {
                Some(e) => e,
                None => NodeState::new(&node.kind, &self.device),
            };
            // External data the operator reads (fingerprint of a file), outside the graph.
            if let Some(op) = state.operator.as_ref() {
                op.external_signature(&params, self.project_folder.as_deref()).hash(&mut h);
            }
            let signature = h.finish();
            let binding_warning = warning.clone();
            state.warning = merge_warnings(warning, state.operator.as_ref().and_then(|op| op.warning()));
            state.revision = graph.revision();
            state.resolved = resolved.clone();
            // Out of GPU memory and nothing changed since: the node stays in error, no retry.
            if blocked_by_memory(&state, signature, self.memory_epoch) {
                self.states.insert(id, state);
                report.reused.push(id);
                continue;
            }
            let time_dependent = state.operator.as_ref().is_some_and(|op| op.time_dependent(&params));
            // A moving preview is drawn only when someone looks at it: a target of this
            // evaluation, or a node reading one of its Texture outputs. It is then redrawn at
            // each new instant, or at once if it was left undrawn.
            let animated_preview = state.operator.as_ref().is_some_and(|op| op.animated_preview(&params));
            let preview_watched = !animated_preview
                || outputs.contains(&id)
                || texture_read.get_or_insert_with(|| texture_sources(graph, &order)).contains(&id);
            let preview_moves = animated_preview && preview_watched && (state.time != time || state.preview_stale);
            // A node waiting for external data (first video frame) is recomputed on every pass,
            // even at the same instant: this is how its decoding advances.
            let waiting_for_data = state.operator.as_ref().is_some_and(|op| !op.ready());
            let dirty = !state.evaluated
                || state.signature != signature
                || waiting_for_data
                || preview_moves
                || (time_dependent && (state.time != time || ableton_changed));
            if !dirty {
                self.states.insert(id, state);
                report.reused.push(id);
                continue;
            }

            if !timing_started {
                timing_started = true;
                frame_timing = self.timer.as_mut().and_then(|m| m.begin(&mut encoder));
            }
            // Per-node time step: the time elapsed since its last computation (not since the last
            // global evaluation), so that a node evaluated less often (animated preview) advances
            // at the same speed as in the output. Capped at one second: a time jump (going back,
            // node not evaluated for a long time) is not read as a long frame.
            let dt = if state.evaluated { (time - state.time).clamp(0.0, 1.0) } else { 0.0 };
            state.dt = dt;
            let start = Instant::now();
            // GPU allocations of this node (output texture, operator resources) are captured here:
            // an out-of-memory error makes this node fail, the others keep rendering.
            state.out_of_memory = None;
            let memory_scope = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
            // Output texture at the resolved resolution and format (recycled if it changes).
            if let Some(s) = spec
                && state.texture.as_ref().is_none_or(|t| (t.width, t.height, t.format) != (s.width, s.height, s.format))
            {
                if let Some(t) = state.texture.take() {
                    self.return_texture(t);
                }
                state.texture = Some(self.take_texture(s));
                state.image_valid = false;
            }
            state.spec = spec;

            // Required inputs with no link: tolerated while editing, reported here on the node.
            let missing: Vec<&str> = def
                .map(|k| {
                    k.inputs
                        .iter()
                        .filter(|p| !p.optional && !links.contains_key(&p.name))
                        .map(|p| p.name.as_str())
                        .collect()
                })
                .unwrap_or_default();

            let mut changed = false;
            if !missing.is_empty() {
                // Like an operator error: last frame (or last relayed source) kept, so the projector
                // output does not go black while a link is rewired live.
                let names = missing.join(", ");
                state.error = Some(if missing.len() > 1 {
                    projekt_i18n::t!("engine.error.inputs_unlinked", names = names)
                } else {
                    projekt_i18n::t!("engine.error.input_unlinked", names = names)
                });
            } else if let Some(op) = state.operator.as_mut() {
                let inputs: BTreeMap<String, Input> = ports
                    .iter()
                    .map(|(port, src)| {
                        let src_id = &src.node;
                        let input = Input {
                            texture: self.port_texture(*src_id, &src.port).cloned(),
                            value: self.states.get(src_id).and_then(|e| e.channels.first()).map(|(_, v)| *v),
                            channels: self.states.get(src_id).map_or_else(Vec::new, |e| e.channels.clone()),
                            geometry: self.states.get(src_id).and_then(|e| e.geometry.clone()),
                            version: self.states.get(src_id).map_or(0, |e| e.version),
                        };
                        (port.clone(), input)
                    })
                    .collect();
                let mut ctx = Context {
                    device: &self.device,
                    queue: &self.queue,
                    encoder: &mut encoder,
                    node: id,
                    params: Params::new(node, def).with_resolved(&state.resolved).with_node_hash(params_hash),
                    time,
                    dt,
                    output: state.texture.as_ref(),
                    project_resolution: project,
                    project_folder: self.project_folder.as_deref(),
                    ableton: self.ableton.as_ref(),
                    inputs: &inputs,
                    states: &self.states,
                    pending: &pending,
                    resources: &mut self.resources,
                    preview_watched,
                };
                state.preview_stale = !preview_watched;
                match op.evaluate(&mut ctx) {
                    Ok(r) => {
                        state.error = None;
                        changed = true;
                        match r {
                            OpResult::Image => state.image_valid = true,
                            OpResult::Value(v) => state.channels = vec![("value".to_string(), v)],
                            OpResult::Channels(c) => state.channels = c,
                            OpResult::ChannelsAndImage(c) => {
                                state.channels = c;
                                state.image_valid = true;
                            }
                            OpResult::Geometry(g) => {
                                state.geometry = Some(g);
                                state.image_valid = true;
                            }
                            OpResult::GeometryWithError(g, message) => {
                                state.geometry = Some(g);
                                state.image_valid = true;
                                state.error = Some(message);
                            }
                            OpResult::Relay(port) => state.source = links.get(&port).copied(),
                            OpResult::Unchanged => changed = false,
                        }
                    }
                    Err(message) => state.error = Some(message),
                }
                state.info = op.info();
                state.table = op.table();
                state.warning = merge_warnings(binding_warning, op.warning());
                state.captured_level = op.captured_level();
                state.extras = op.secondary_textures().into_iter().collect();
            } else {
                state.error = Some(projekt_i18n::t!("engine.error.no_operator", kind = node.kind));
            }
            if let Some(error) = pollster::block_on(memory_scope.pop()) {
                let mark = OutOfMemory { signature, epoch: self.memory_epoch };
                fail_out_of_memory(&mut state, &self.device, id, &error, mark);
                // The cached bind groups must not keep alive textures that are being freed.
                self.resources.passes.clear();
                // Changed: downstream nodes see the lost texture and their version moves.
                changed = true;
            }
            // No valid image yet (first computation failed, or new texture): transparent.
            if !state.image_valid
                && let Some(t) = &state.texture
            {
                fullscreen::fullscreen_pass(&mut encoder, &t.view, wgpu::Color::TRANSPARENT, None);
                state.image_valid = true;
                changed = true;
            }
            if changed {
                state.version += 1;
            }
            state.evaluated = true;
            state.signature = signature;
            state.time = time;
            let elapsed = start.elapsed();
            state.duration = Some(elapsed);
            cpu_nodes.push((id, elapsed));
            if let (Some(m), Some(img)) = (self.timer.as_ref(), frame_timing.as_mut()) {
                m.node_finished(img, &mut encoder, id);
            }
            self.states.insert(id, state);
            report.recomputed.push(id);
        }
        // A node the frame did not walk (no output needs it) has no current GPU cost: its last one is cleared.
        for (id, e) in self.states.iter_mut() {
            if !walked.contains(id) {
                e.gpu = None;
            }
        }
        if report.recomputed.iter().any(|id| self.states.get(id).is_some_and(|e| e.kind == "output.screen")) {
            let now = Instant::now();
            self.output_frames.push_back(now);
            while self.output_frames.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(2)) {
                self.output_frames.pop_front();
            }
        }
        if report.recomputed.is_empty() {
            // Nothing recomputed: the last GPU measurement no longer describes the current frame.
            self.gpu.current = false;
            self.cpu.record(cpu_start.elapsed(), cpu_nodes);
            return Ok(report);
        }
        if frame_timing.is_none() {
            // Frame recomputed but not measured (all readback buffers in flight).
            self.gpu.current = false;
        }
        if let (Some(m), Some(img)) = (self.timer.as_mut(), frame_timing.as_ref()) {
            m.finish(img, &mut encoder);
        }
        self.queue.submit(Some(encoder.finish()));
        if let (Some(m), Some(img)) = (self.timer.as_mut(), frame_timing) {
            m.after_submission(img);
        }
        self.cpu.record(cpu_start.elapsed(), cpu_nodes);
        Ok(report)
    }

    /// Reads an RG16Float texture (the "motion" output of `texture.video`): returns
    /// (width, height, values) with two floats (x, y) per texel, row by row.
    pub fn read_rg16f(&self, node: NodeId, port: &str) -> Result<(u32, u32, Vec<f32>), EngineError> {
        let t = self.port_texture(node, port).ok_or(EngineError::NoTexture(node))?;
        let (l, h) = (t.width, t.height);
        let row_bytes = l * 4;
        let aligned_row = row_bytes.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("projekt.readback"),
            size: (aligned_row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(aligned_row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| EngineError::Read(e.to_string()))?;
        rx.recv().map_err(|e| EngineError::Read(e.to_string()))?.map_err(|e| EngineError::Read(e.to_string()))?;
        let data = buffer.slice(..).get_mapped_range().map_err(|e| EngineError::Read(e.to_string()))?;
        let mut output = Vec::with_capacity((l * h * 2) as usize);
        for y in 0..h {
            let row = &data[(y * aligned_row) as usize..][..row_bytes as usize];
            for c in row.as_chunks::<2>().0 {
                output.push(f16_to_f32(u16::from_le_bytes([c[0], c[1]])));
            }
        }
        drop(data);
        buffer.unmap();
        Ok((l, h, output))
    }

    /// Reads a node's texture on the CPU as RGBA8, waiting for the GPU: for offline rendering
    /// and tests only. A running interface uses [`Engine::request_rgba8`].
    pub fn read_rgba8(&self, node: NodeId) -> Result<image::RgbaImage, EngineError> {
        let mut request = self.request_rgba8(node)?;
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| EngineError::Read(e.to_string()))?;
        request.try_take().unwrap_or_else(|| Err(EngineError::Read("the GPU did not map the buffer".into())))
    }

    /// Submits the copy of a node's current texture and returns at once: the image is collected
    /// a frame or more later with [`ImageRequest::try_take`].
    pub fn request_rgba8(&self, node: NodeId) -> Result<ImageRequest, EngineError> {
        let t = self.node_texture(node).ok_or(EngineError::NoTexture(node))?;
        Ok(ImageRequest::submit(&self.device, &self.queue, t))
    }
}

/// What computes the value of a parameter key in place of the entered one.
enum Driver<'a> {
    Binding(&'a projekt_graph::Binding),
    Expression(&'a projekt_graph::Expression),
}

/// Parameter value produced by a binding: `x` on all components (except the alpha of a
/// color), in the base's type, clamped to the parameter's range.
/// Value of a channel, zero when it is not finite.
fn finite(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

fn bound_value(base: &ParamValue, x: f32, pd: Option<&projekt_graph::ParamDef>) -> ParamValue {
    let x = finite(x);
    let x = match pd {
        Some(p) => x.clamp(p.min.unwrap_or(f32::MIN), p.max.unwrap_or(f32::MAX)),
        None => x,
    };
    match base {
        ParamValue::Float(_) => ParamValue::Float(x),
        ParamValue::Int(_) => ParamValue::Int(x.round() as i32),
        ParamValue::Vec2(_) => ParamValue::Vec2([x; 2]),
        ParamValue::Vec3(_) => ParamValue::Vec3([x; 3]),
        ParamValue::Color(c) => ParamValue::Color([x, x, x, c[3]]),
        other => other.clone(),
    }
}

fn f16_to_f32(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exponent = ((bits >> 10) & 0x1f) as i32;
    let mantissa = (bits & 0x3ff) as f32;
    match exponent {
        0 => sign * mantissa * 2f32.powi(-24),
        31 => {
            if mantissa == 0.0 {
                sign * f32::INFINITY
            } else {
                f32::NAN
            }
        }
        e => sign * (1.0 + mantissa / 1024.0) * 2f32.powi(e - 15),
    }
}

#[cfg(test)]
mod tests_gpu_times {
    use super::*;
    use crate::tests::{add_node, engine};
    use projekt_graph::History;

    fn image(nodes: &[(u64, u64)], total_ms: u64) -> FrameTimings {
        FrameTimings {
            nodes: nodes.iter().map(|(id, ms)| (NodeId(*id), Duration::from_millis(*ms))).collect(),
            total: Duration::from_millis(total_ms),
            previews: false,
        }
    }

    fn previews(total_ms: u64) -> FrameTimings {
        FrameTimings { total: Duration::from_millis(total_ms), previews: true, ..Default::default() }
    }

    #[test]
    fn no_measurement_gives_no_value() {
        let t = GpuTimes::default();
        assert_eq!(t.image(), None);
        assert!(!t.current);
    }

    #[test]
    fn frame_adds_nodes_and_previews() {
        let mut t = GpuTimes::default();
        t.integrate(&previews(1));
        assert_eq!(t.image(), Some(Duration::from_millis(1)), "aperçus seuls");
        assert!(!t.current, "aucune image de nœuds relue");
        t.integrate(&image(&[(1, 2), (2, 3)], 5));
        assert_eq!(t.image(), Some(Duration::from_millis(6)));
        assert!(t.current);
    }

    #[test]
    fn reused_frame_keeps_value_but_is_no_longer_current() {
        let mut t = GpuTimes::default();
        t.integrate(&image(&[(1, 4)], 4));
        t.integrate(&image(&[], 0));
        assert_eq!(t.image(), Some(Duration::from_millis(4)), "la dernière mesure reste affichée");
        assert!(!t.current, "elle ne vient plus de l'image courante");
        t.integrate(&image(&[(1, 7)], 7));
        assert_eq!(t.image(), Some(Duration::from_millis(7)));
        assert!(t.current);
    }

    /// `collect_gpu` without timestamp queries: measurements read back are fed to it directly.
    #[test]
    fn storing_measurements_updates_nodes_and_frame() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let a = add_node(&mut g, "texture.color");
        let b = add_node(&mut g, "texture.color");
        e.evaluate(g.graph(), 0.0, &[a, b]).unwrap();
        // Any real measurements from this evaluation are ignored: start from a known state.
        e.gpu = GpuTimes::default();
        e.store_gpu_measurements(vec![image(&[(a.0, 2), (b.0, 3), (9999, 1)], 6), previews(1)]);
        assert_eq!(e.gpu_cost(a), Some(Duration::from_millis(2)));
        assert_eq!(e.gpu_cost(b), Some(Duration::from_millis(3)));
        assert_eq!(e.gpu_cost(NodeId(9999)), None, "nœud inconnu ignoré");
        assert_eq!(e.gpu_frame(), Some(Duration::from_millis(7)));
        assert!(e.gpu_frame_current());
        assert_eq!(e.gpu_costs()[0].0, b, "du plus lourd au plus léger");
        e.store_gpu_measurements(vec![image(&[], 0)]);
        assert_eq!(e.gpu_frame(), Some(Duration::from_millis(7)));
        assert!(!e.gpu_frame_current());
        assert_eq!(e.gpu_cost(a), Some(Duration::from_millis(2)), "coût par nœud conservé");
    }
}

#[cfg(test)]
mod tests_out_of_memory {
    use super::*;

    fn out_of_memory() -> wgpu::Error {
        wgpu::Error::OutOfMemory { source: "allocation of a texture failed".into() }
    }

    /// An out-of-memory error captured during a node's evaluation becomes an error of that node,
    /// in French, and releases its texture. Nothing panics: the engine keeps evaluating.
    #[test]
    fn out_of_memory_becomes_a_node_error() {
        let Some(engine) = crate::tests::engine() else { return };
        let device = engine.device();
        let mut state = NodeState::new("channels.constant", device);
        state.texture = Some(create_texture(device, 8, 8, TextureFormat::Rgba8, "test"));
        state.image_valid = true;
        let mark = OutOfMemory { signature: 7, epoch: 0 };

        fail_out_of_memory(&mut state, device, NodeId(3), &out_of_memory(), mark);

        let error = state.error.as_deref().expect("the node is in error");
        assert!(error.starts_with("Mémoire graphique insuffisante"), "message: {error}");
        assert!(error.contains("résolution"), "the message suggests what to do: {error}");
        assert!(state.texture.is_none(), "the texture is released");
        assert!(!state.image_valid);
        assert!(state.operator.is_some(), "a fresh operator replaces the one that failed");
        assert_eq!(state.out_of_memory, Some(mark));
    }

    /// The node is not evaluated again while its signature and the memory epoch are unchanged
    /// (no allocation retried every frame), and is evaluated again as soon as one of them changes.
    #[test]
    fn a_failed_node_waits_for_a_change() {
        let Some(engine) = crate::tests::engine() else { return };
        let device = engine.device();
        let mut state = NodeState::new("channels.constant", device);
        fail_out_of_memory(&mut state, device, NodeId(3), &out_of_memory(), OutOfMemory { signature: 7, epoch: 2 });

        assert!(blocked_by_memory(&state, 7, 2), "same inputs and memory: no retry");
        assert!(!blocked_by_memory(&state, 8, 2), "parameters or inputs changed: retry");
        assert!(!blocked_by_memory(&state, 7, 3), "memory released (node removed): retry");
    }

    /// A node that did not run out of memory is never blocked.
    #[test]
    fn a_healthy_node_is_never_blocked() {
        let Some(engine) = crate::tests::engine() else { return };
        let state = NodeState::new("channels.constant", engine.device());
        assert!(!blocked_by_memory(&state, 7, 0));
    }
}

/// What recomputes a node: the content of its signature.
#[cfg(test)]
mod tests_signature {
    use projekt_graph::{Binding, Command, Graph, History, NodeId, ParamValue};

    use super::{Engine, Params, registry};
    use crate::tests::*;

    /// Evaluates at a fixed instant (time-dependent nodes are not recomputed for that), and
    /// returns the recomputed nodes.
    fn recomputed(e: &mut Engine, g: &History, outputs: &[NodeId]) -> Vec<NodeId> {
        e.evaluate(g.graph(), 0.0, outputs).unwrap().recomputed
    }

    fn keys(last: f32) -> ParamValue {
        ParamValue::Text(format!(r#"[{{"t": 0, "v": 0}}, {{"t": 2, "v": {last}}}]"#))
    }

    #[test]
    fn a_parameter_or_a_key_recomputes_and_nothing_else_does() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let k = add_node(&mut g, "channels.keyframes");
        param(&mut g, k, "keys", keys(1.0));
        let c = add_node(&mut g, "texture.color");
        let all = [k, c];
        assert_eq!(recomputed(&mut e, &g, &all), all);
        assert!(recomputed(&mut e, &g, &all).is_empty());

        // One value of one key.
        param(&mut g, k, "keys", keys(2.0));
        assert_eq!(recomputed(&mut e, &g, &all), vec![k]);
        assert!(recomputed(&mut e, &g, &all).is_empty());
        g.undo().unwrap();
        assert_eq!(recomputed(&mut e, &g, &all), vec![k]);
        g.redo().unwrap();
        assert_eq!(recomputed(&mut e, &g, &all), vec![k]);

        param(&mut g, c, "color", ParamValue::Color([0.5, 0.0, 0.0, 1.0]));
        assert_eq!(recomputed(&mut e, &g, &all), vec![c]);

        // The same values again, a move, a rename and a reloaded graph change nothing.
        param(&mut g, c, "color", ParamValue::Color([0.5, 0.0, 0.0, 1.0]));
        g.apply(Command::MoveNode { node: c, position: [10.0, 20.0] }).unwrap();
        g.apply(Command::RenameNode { node: k, name: "Curve".into() }).unwrap();
        assert!(recomputed(&mut e, &g, &all).is_empty());
        let reloaded = History::new(Graph::from_json(&g.graph().to_json()).unwrap());
        assert!(recomputed(&mut e, &reloaded, &all).is_empty());
    }

    #[test]
    fn a_link_recomputes_the_node_that_reads_it() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let a = add_node(&mut g, "texture.color");
        let b = add_node(&mut g, "texture.color");
        let m = add_node(&mut g, "texture.mix");
        link(&mut g, a, m, "a");
        link(&mut g, a, m, "b");
        let all = [a, b, m];
        recomputed(&mut e, &g, &all);
        assert!(recomputed(&mut e, &g, &all).is_empty());
        unlink(&mut g, a, m, "b");
        link(&mut g, b, m, "b");
        assert_eq!(recomputed(&mut e, &g, &all), vec![m]);
        assert!(recomputed(&mut e, &g, &all).is_empty());
    }

    #[test]
    fn a_modulation_binding_recomputes_the_bound_node() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let k = add_node(&mut g, "channels.keyframes");
        param(&mut g, k, "keys", keys(1.0));
        let n = add_node(&mut g, "texture.noise");
        param(&mut g, n, "speed", ParamValue::Float(0.0));
        let all = [k, n];
        recomputed(&mut e, &g, &all);
        let channel = e.channels(k)[0].0.clone();
        let mut binding = Binding::new(k, &channel);
        binding.offset = 3.0;
        g.apply(Command::BindParam { node: n, param: "scale".into(), binding: binding.clone() }).unwrap();
        assert_eq!(recomputed(&mut e, &g, &all), vec![n]);
        assert!(recomputed(&mut e, &g, &all).is_empty());
        binding.offset = 5.0;
        g.apply(Command::BindParam { node: n, param: "scale".into(), binding }).unwrap();
        assert_eq!(recomputed(&mut e, &g, &all), vec![n]);
        // A new result of the source reaches the bound node.
        param(&mut g, k, "keys", ParamValue::Text(r#"[{"t": 0, "v": 1}]"#.into()));
        assert_eq!(recomputed(&mut e, &g, &all), all);
        g.apply(Command::UnbindParam { node: n, param: "scale".into() }).unwrap();
        assert_eq!(recomputed(&mut e, &g, &all), vec![n]);
        assert!(recomputed(&mut e, &g, &all).is_empty());
    }

    #[test]
    fn resolution_project_folder_and_external_file_recompute() {
        let Some(mut e) = engine() else { return };
        let folder = std::env::temp_dir().join(format!("projekt-signature-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("cues.srt");
        std::fs::write(&file, "1\n00:00:00,000 --> 00:00:01,000\nOne\n").unwrap();
        let mut g = History::new(Graph::new());
        let s = add_node(&mut g, "texture.subtitles");
        param(&mut g, s, "file", ParamValue::Text("cues.srt".into()));
        e.set_project_folder(Some(&folder));
        recomputed(&mut e, &g, &[s]);
        assert!(recomputed(&mut e, &g, &[s]).is_empty());

        std::fs::write(&file, "1\n00:00:00,000 --> 00:00:01,000\nAnother one\n").unwrap();
        // Files are checked at most twice per second: the change is made visible at once.
        crate::files::expire_stamp(&file);
        assert_eq!(recomputed(&mut e, &g, &[s]), vec![s]);
        assert!(recomputed(&mut e, &g, &[s]).is_empty());

        e.set_resolution(32, 18);
        assert_eq!(recomputed(&mut e, &g, &[s]), vec![s]);
        e.set_project_folder(None);
        assert_eq!(recomputed(&mut e, &g, &[s]), vec![s]);
        assert!(recomputed(&mut e, &g, &[s]).is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn fingerprint_follows_node_and_bound_values() {
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.noise");
        let def = registry().get("texture.noise");
        let fingerprint = |g: &History, bound: Option<f32>| {
            let resolved = bound.map(|v| [("scale".to_string(), ParamValue::Float(v))].into_iter().collect());
            let node = g.graph().node(n).unwrap();
            let mut params = Params::new(node, def);
            if let Some(r) = &resolved {
                params = params.with_resolved(r);
            }
            let print = params.fingerprint();
            assert_eq!(print, params.with_node_hash(g.graph().params_hash(n)).fingerprint());
            print
        };
        let base = fingerprint(&g, None);
        assert_eq!(base, fingerprint(&g, None));
        assert_ne!(base, fingerprint(&g, Some(1.0)));
        assert_ne!(fingerprint(&g, Some(1.0)), fingerprint(&g, Some(2.0)));
        param(&mut g, n, "speed", ParamValue::Float(2.5));
        assert_ne!(base, fingerprint(&g, None));
    }
}
