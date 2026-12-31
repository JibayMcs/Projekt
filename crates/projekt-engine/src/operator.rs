//! The contract of an operator: what the engine gives it ([`Context`]) and what it returns
//! ([`OpResult`]). Each node type of the registry has an operator, declared with
//! [`operator!`](crate::operator) in a file of `src/operators/`; the engine creates one
//! instance per graph node and keeps it as long as the node exists.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use projekt_graph::{TextureFormat, Node, NodeId, NodeKindDef, ParamValue, hash_param_map, hash_params};

use crate::compute::ComputePipeline;
use crate::input::InputFrame;
use crate::geometry::Geometry;
use crate::operators::channels_table::TableData;
use crate::pass_cache::PassCache;
use crate::bindings::{Binding, BindingKind};
use crate::fullscreen::{FullscreenPipeline, Uniforms};
use crate::render3d::{Target3d, Render3dConfig, Draw, Render3dPipeline};

/// What a node does on each recomputation. The instance belongs to the node: its fields are
/// its persistent state from one frame to the next (previous image for feedback, video
/// decoder, pipeline compiled from user code...).
pub trait Operator {
    /// Called once, when the instance is created, before the first evaluation.
    fn prepare(&mut self, _device: &wgpu::Device) {}

    /// True if the result depends on time: the node is then recomputed as soon as the time
    /// changes, even if neither its parameters nor its inputs have changed.
    ///
    /// Only for a result (image, channels, geometry) that changes with time. A node whose
    /// result is still but whose displayed image moves (a rotating preview) answers false here
    /// and true to [`Operator::animated_preview`].
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        false
    }

    /// True if the image the node draws moves with time even when its result does not (the
    /// slowly rotating preview of a Geometry node). The engine redraws it at each new instant
    /// only when someone looks at it: the node is one of the targets given to
    /// [`crate::Engine::evaluate`] (a preview on screen, an MCP read), or another node reads one
    /// of its Texture outputs. Otherwise, a node that is only a dependency (of a 3D render, an
    /// export) is recomputed only when its parameters, inputs or external data change.
    fn animated_preview(&self, _params: &Params<'_>) -> bool {
        false
    }

    /// Input ports the node reads in the current frame, given its resolved parameters (the
    /// bound ones included). `None`, the default, means every linked input.
    ///
    /// The engine evaluates only the upstream nodes of the returned ports: a node reached only
    /// through an input left out is not evaluated (its state, and its decoder, are kept). The
    /// list must contain each port read this frame, and may contain more. It is asked before
    /// `evaluate`, so it cannot see the state that `evaluate` will update: it should predict it.
    fn needed_inputs(&self, _params: &Params<'_>) -> Option<Vec<String>> {
        None
    }

    /// Fingerprint of external data the result depends on (size and modification time of a
    /// file the node reads, for example), added to the signature of the node: a change
    /// recomputes it even if neither its parameters, its inputs nor the time changed. 0 by
    /// default.
    ///
    /// Asked on every frame for every walked node: a file is read through
    /// [`crate::files::stamp`], which asks the system at most twice per second.
    fn external_signature(&self, _params: &Params<'_>, _project_folder: Option<&std::path::Path>) -> u64 {
        0
    }

    /// Computes the result of the node. For a Texture node, the output texture (at the right
    /// resolution and format) is in [`Context::output`].
    ///
    /// An error (`Err(message)`) is carried by the node ([`crate::Engine::error`]) and never
    /// stops rendering: the node keeps its last valid image.
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String>;

    /// Table held by the node (`channels.table`), whose cells the `cell` function of the
    /// expressions reads. Read after each evaluation. None by default.
    fn table(&self) -> Option<Rc<TableData>> {
        None
    }

    /// False while the node waits for external data to produce its image (first frame of a
    /// video not yet decoded). Offline rendering (`--snapshot`) waits until it is ready.
    fn ready(&self) -> bool {
        true
    }

    /// Information text displayed on the node, read after each evaluation (for example the
    /// accelerator, the resolution and the frame rate of a video).
    fn info(&self) -> Option<String> {
        None
    }

    /// Non-blocking warning of the node, read on every frame (a parameter that was repaired
    /// to be usable, for example). It is shown next to the warnings of the bindings.
    fn warning(&self) -> Option<String> {
        None
    }

    /// RMS level captured before gain, read after each evaluation: `Some` only when the node
    /// captures an open device (silence diagnostic, independent of `gain`). None by default.
    fn captured_level(&self) -> Option<f32> {
        None
    }

    /// Command sent to the node from outside (interface, MCP), outside the parameters: for
    /// example `play`, `pause` or `seek` for `audio.player`. None by default.
    fn command(&mut self, name: &str, _value: f32) -> Result<(), String> {
        Err(projekt_i18n::t!("engine.operator.unknown_command_node", name = name))
    }

    /// Textures of the Texture outputs other than the main one (`output`), by port name: the
    /// downstream nodes connected to this port receive them instead of the output texture.
    /// Read after each evaluation; the operator creates and fills them itself (the engine does
    /// not manage them). The `format` of a secondary [`NodeTexture`] is indicative.
    fn secondary_textures(&self) -> Vec<(String, NodeTexture)> {
        Vec::new()
    }

    /// Estimate, in bytes, of the GPU memory the operator owns beyond its output and its
    /// [`Operator::secondary_textures`]: depth buffers, uploaded planes, intermediate targets...
    /// Read by [`crate::Engine::gpu_memory`]. 0 by default.
    fn gpu_bytes(&self) -> u64 {
        0
    }
}

/// What an evaluation produced.
#[derive(Debug, Clone, PartialEq)]
pub enum OpResult {
    /// The output texture has been drawn.
    Image,
    /// Scalar value (`value.lfo` node): it becomes the `value` channel.
    Value(f32),
    /// Named channels (Channels nodes): `(name, value)`, in list order.
    Channels(Vec<(String, f32)>),
    /// Named channels, and the output texture has been drawn too: a Channels node that also
    /// has a Texture output (hand tracking skeleton, see [`crate::hands`]). The texture is the
    /// node texture ([`Context::output`]), published on the secondary port by
    /// [`Operator::secondary_textures`].
    ChannelsAndImage(Vec<(String, f32)>),
    /// Geometry produced (Geometry nodes): it becomes the value of the `Geometry` output port
    /// for downstream nodes. The node also drew its preview in the output texture.
    Geometry(Rc<Geometry>),
    /// Like [`OpResult::Geometry`] for a node in error whose output goes on without its own part:
    /// what it receives still reaches the downstream nodes (a chain of particle forces).
    GeometryWithError(Rc<Geometry>, String),
    /// The node shows the texture received on this input, without copying (e.g. `output.screen`).
    Relay(String),
    /// Nothing changed: dependents keep their result.
    Unchanged,
}

/// Operator factory for a node type, registered by [`operator!`](crate::operator).
pub struct OperatorFactory {
    /// Identifier of the node type (the one in the `projekt-graph` registry).
    pub kind: &'static str,
    pub create: fn() -> Box<dyn Operator>,
}

inventory::collect!(OperatorFactory);

/// Generic factory for an operator that has a default value.
pub fn create_default<T: Operator + Default + 'static>() -> Box<dyn Operator> {
    Box::new(T::default())
}

/// Factory registered for a node type.
pub fn factory(kind: &str) -> Option<&'static OperatorFactory> {
    inventory::iter::<OperatorFactory>.into_iter().find(|f| f.kind == kind)
}

/// All the registered factories (used by the consistency tests with the registry).
pub fn factories() -> impl Iterator<Item = &'static OperatorFactory> {
    inventory::iter::<OperatorFactory>.into_iter()
}

/// Declares the operator of a node type, from any file of the crate (in practice
/// `src/operators/<name>.rs`):
///
/// ```ignore
/// operator!("texture.color", Color);            // Color: Operator + Default
/// operator!("texture.x", factory = create_x);     // fn create_x() -> Box<dyn Operator>
/// ```
#[macro_export]
macro_rules! operator {
    ($kind:literal, factory = $create:path) => {
        $crate::inventory::submit! {
            $crate::OperatorFactory { kind: $kind, create: $create }
        }
    };
    ($kind:literal, $type:ty) => {
        $crate::inventory::submit! {
            $crate::OperatorFactory { kind: $kind, create: $crate::create_default::<$type> }
        }
    };
}

/// Parameters of a node, registry default values included.
#[derive(Clone, Copy)]
pub struct Params<'a> {
    node: &'a Node,
    def: Option<&'a NodeKindDef>,
    /// Values of the parameters bound to a channel, resolved for this evaluation.
    resolved: Option<&'a BTreeMap<String, ParamValue>>,
    /// Hash of the node parameters memorized by the graph (see `Graph::params_hash`).
    node_hash: Option<u64>,
}

impl<'a> Params<'a> {
    pub fn new(node: &'a Node, def: Option<&'a NodeKindDef>) -> Self {
        Self { node, def, resolved: None, node_hash: None }
    }

    /// Same parameters, the parameters bound to a channel taking their resolved value.
    pub fn with_resolved(self, resolved: &'a BTreeMap<String, ParamValue>) -> Self {
        Self { resolved: Some(resolved), ..self }
    }

    /// Same parameters, with the hash of the node values the graph already knows, so that
    /// [`Params::fingerprint`] does not compute it again.
    pub(crate) fn with_node_hash(self, hash: u64) -> Self {
        Self { node_hash: Some(hash), ..self }
    }

    /// Fingerprint of all the parameters (node values and resolved bound values): changes as
    /// soon as a parameter changes.
    /// Used by operators that cache their result.
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        self.node_hash.unwrap_or_else(|| hash_params(&self.node.params)).hash(&mut h);
        self.resolved.is_some().hash(&mut h);
        if let Some(resolved) = self.resolved {
            hash_param_map(resolved, &mut h);
        }
        h.finish()
    }

    /// Value of the parameter (the node's, else the registry default, else `Float(0)`).
    pub fn value(&self, id: &str) -> ParamValue {
        if let Some(v) = self.resolved.and_then(|r| r.get(id)) {
            return v.clone();
        }
        self.node.params.get(id).cloned().unwrap_or_else(|| {
            self.def.and_then(|k| k.param(id)).map(|p| p.default.clone()).unwrap_or(ParamValue::Float(0.0))
        })
    }

    /// Float (an integer is converted), 0 otherwise.
    pub fn float(&self, id: &str) -> f32 {
        match self.value(id) {
            ParamValue::Float(f) => f,
            ParamValue::Int(i) => i as f32,
            _ => 0.0,
        }
    }

    /// Integer (a float is truncated), 0 otherwise.
    pub fn int(&self, id: &str) -> i32 {
        match self.value(id) {
            ParamValue::Int(i) => i,
            ParamValue::Float(f) => f as i32,
            _ => 0,
        }
    }

    pub fn bool(&self, id: &str) -> bool {
        matches!(self.value(id), ParamValue::Bool(true))
    }

    pub fn vec2(&self, id: &str) -> [f32; 2] {
        match self.value(id) {
            ParamValue::Vec2(v) => v,
            _ => [0.0; 2],
        }
    }

    pub fn vec3(&self, id: &str) -> [f32; 3] {
        match self.value(id) {
            ParamValue::Vec3(v) => v,
            _ => [0.0; 3],
        }
    }

    /// List of points (normalized image coordinates), empty if the parameter is not a list.
    pub fn points(&self, id: &str) -> Vec<[f32; 2]> {
        match self.value(id) {
            ParamValue::Points(v) => v,
            _ => vec![],
        }
    }

    /// Linear RGBA color, opaque black if the parameter is not a color.
    pub fn color(&self, id: &str) -> [f32; 4] {
        match self.value(id) {
            ParamValue::Color(c) => c,
            _ => [0.0, 0.0, 0.0, 1.0],
        }
    }

    pub fn text(&self, id: &str) -> String {
        match self.value(id) {
            ParamValue::Text(t) => t,
            _ => String::new(),
        }
    }
}

/// A texture: view, size and format.
#[derive(Clone)]
pub struct NodeTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
    pub format: TextureFormat,
}

/// Texture array: `layers.len()` textures of the same size. Each layer is written as a render
/// target (`layers[i]`), and `view` is sampled by layer index in WGSL (`texture_2d_array`).
pub struct NodeTextureArray {
    /// Keeps the GPU texture alive (the views reference it).
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub layers: Vec<wgpu::TextureView>,
    pub width: u32,
    pub height: u32,
    pub format: TextureFormat,
}

/// What arrives on a connected input.
#[derive(Clone, Default)]
pub struct Input {
    /// Texture of the upstream node (Texture inputs).
    pub texture: Option<NodeTexture>,
    /// First channel of the upstream node (backward compatible with scalar inputs).
    pub value: Option<f32>,
    /// All the named channels of the upstream node (Channels inputs).
    pub channels: Vec<(String, f32)>,
    /// Geometry of the upstream node (Geometry inputs).
    pub geometry: Option<Rc<Geometry>>,
    /// Version of the upstream node: it moves each time its output changes, so a node can keep
    /// what it derives from an input (for example the lighting maps of an environment texture)
    /// as long as the version stays the same.
    pub version: u64,
}

/// Resources shared by all the operators: sampler, empty texture, cached pipelines.
pub struct Resources {
    pub(crate) sampler: wgpu::Sampler,
    pub(crate) empty: wgpu::TextureView,
    pipelines: HashMap<(String, wgpu::TextureFormat), Result<Rc<FullscreenPipeline>, String>>,
    pipelines_compute: HashMap<String, Result<Rc<ComputePipeline>, String>>,
    pipelines_3d: HashMap<(String, wgpu::TextureFormat), Result<Rc<Render3dPipeline>, String>>,
    /// Uniform buffers and bind groups of the passes, reused from one frame to the next.
    pub(crate) passes: PassCache,
    /// Keyboard and mouse state of the frame, read through [`Context::input_frame`].
    pub(crate) input: InputFrame,
    /// Offline rendering (video export): the clock of [`Context::now`] is the project time.
    pub(crate) offline: bool,
    /// Results computed in the render order, even live (snapshots, see [`Context::synchronous`]).
    pub(crate) synchronous: bool,
    /// Instant of the project time 0 in offline rendering.
    pub(crate) origin: std::time::Instant,
    /// State of the cue list, read by the `channels.cue` nodes.
    pub(crate) cue_status: crate::cues::CueStatus,
    /// Cue triggers asked by the `channels.cue` nodes, taken by the application.
    pub(crate) cue_requests: Vec<crate::cues::CueAction>,
    /// Depth model shared by the nodes that estimate depth, alive while one of them holds it.
    depth: std::rc::Weak<std::cell::RefCell<crate::depth_model::SharedModel>>,
    /// Replaces the provider of the process (tests).
    pub(crate) depth_provider: Option<crate::depth_model::Provider>,
}

impl Resources {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("projekt.sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let empty = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.empty"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        Self { sampler, empty, pipelines: HashMap::new(), pipelines_compute: HashMap::new(), pipelines_3d: HashMap::new(), passes: PassCache::default(), input: InputFrame::default(), offline: false, synchronous: false, origin: std::time::Instant::now(), cue_status: Default::default(), cue_requests: Vec::new(), depth: Default::default(), depth_provider: None }
    }
}

/// wgpu format of a node texture format.
pub fn wgpu_format(f: TextureFormat) -> wgpu::TextureFormat {
    match f {
        TextureFormat::Rgba16Float => wgpu::TextureFormat::Rgba16Float,
        TextureFormat::Rgba8 => wgpu::TextureFormat::Rgba8Unorm,
    }
}

/// Everything an operator has at its disposal for an evaluation.
pub struct Context<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    /// Encoder of the current frame: submitted once all the nodes are encoded.
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub node: NodeId,
    pub params: Params<'a>,
    /// Time in seconds.
    pub time: f32,
    /// Time elapsed since the previous computation of this node, in seconds (0 at the first computation,
    /// or if time did not move; clamped to one second). Specific to the node: a node evaluated every other frame (animated preview) receives the time elapsed since its own last computation.
    /// Exposed to shaders in `u.globals.w`. See `docs/ajouter-un-noeud.md`.
    pub dt: f32,
    /// Output texture of the node (Texture nodes only), already at the resolution and format
    /// resolved for this node.
    pub output: Option<&'a NodeTexture>,
    /// Project resolution.
    pub project_resolution: [u32; 2],
    /// Folder of the project file (base of relative paths), if known.
    pub project_folder: Option<&'a std::path::Path>,
    /// Ableton state of the frame (Projekt Link), `None` without Projekt Link (headless, tests):
    /// the `ableton.*` nodes then return neutral values.
    pub ableton: Option<&'a projekt_link::LinkSnapshot>,
    pub(crate) inputs: &'a BTreeMap<String, Input>,
    pub(crate) states: &'a BTreeMap<NodeId, crate::NodeState>,
    pub(crate) pending: &'a HashSet<NodeId>,
    pub(crate) resources: &'a mut Resources,
    /// See [`Context::preview_watched`].
    pub(crate) preview_watched: bool,
}

impl<'a> Context<'a> {
    /// False when the node has an [`Operator::animated_preview`] that nobody looks at in this
    /// frame (it is only a dependency): the operator may skip drawing it, the engine has the node
    /// evaluated again once it is looked at. Always true for the other nodes.
    pub fn preview_watched(&self) -> bool {
        self.preview_watched
    }

    /// True when a result must be complete when it is read, in the render order: an offline
    /// rendering or a snapshot (see [`crate::Engine::set_synchronous`]). Live, a slow operator may keep its
    /// last result and compute the new one on another thread.
    pub fn synchronous(&self) -> bool {
        self.resources.offline || self.resources.synchronous
    }

    /// True during an offline rendering (video export): operators must not depend on the
    /// wall clock nor play sound, every frame is computed at the project time it shows.
    pub fn offline(&self) -> bool {
        self.resources.offline
    }

    /// Clock of the operators that measure elapsed time (players): the wall clock live, the
    /// project time ([`Context::time`] after a fixed origin) offline, so that two exports give
    /// the same frames.
    pub fn now(&self) -> std::time::Instant {
        if self.resources.offline {
            self.resources.origin + std::time::Duration::from_secs_f64(f64::from(self.time.max(0.0)))
        } else {
            std::time::Instant::now()
        }
    }

    /// The depth model shared by the nodes of this engine (see [`crate::depth_model`]).
    pub(crate) fn depth_model(&mut self) -> Rc<std::cell::RefCell<crate::depth_model::SharedModel>> {
        self.resources.depth.upgrade().unwrap_or_else(|| {
            let model = Rc::default();
            self.resources.depth = Rc::downgrade(&model);
            model
        })
    }

    /// Where the depth model comes from, if the application said it.
    pub(crate) fn depth_provider(&self) -> Option<crate::depth_model::Provider> {
        self.resources.depth_provider.clone().or_else(crate::depth_model::provider)
    }

    /// Keyboard and mouse state of the frame (empty by default), read by `channels.keyboard`
    /// and `channels.mouse`.
    pub fn input_frame(&self) -> &InputFrame {
        &self.resources.input
    }

    /// State of the cue list (see [`crate::Engine::set_cue_status`]).
    pub fn cue_status(&self) -> crate::cues::CueStatus {
        self.resources.cue_status
    }

    /// Asks the application to play a cue (see [`crate::Engine::take_cue_requests`]).
    pub fn request_cue(&mut self, action: crate::cues::CueAction) {
        self.resources.cue_requests.push(action);
    }

    /// What arrives on the `port` input, if it is connected.
    pub fn input(&self, port: &str) -> Option<&Input> {
        self.inputs.get(port)
    }

    /// Texture received on the `port` input.
    pub fn texture(&self, port: &str) -> Option<&NodeTexture> {
        self.inputs.get(port)?.texture.as_ref()
    }

    /// View of the texture received on `port`, or an empty texture (1x1 transparent) if the
    /// input is not connected: handy for optional inputs.
    pub fn view_or_empty(&self, port: &str) -> wgpu::TextureView {
        self.texture(port).map_or_else(|| self.resources.empty.clone(), |t| t.view.clone())
    }

    /// Texture that node `id` had at the end of the previous frame, if `id` has not yet been
    /// evaluated during this frame (a downstream node, or unrelated to this node). `None` if
    /// `id` is already evaluated (its texture is then the current frame's), absent from the
    /// evaluation, or without an image. Used for feedback: reading frame n-1 of a downstream
    /// node without creating a cycle in the graph.
    pub fn previous_texture(&self, id: NodeId) -> Option<&NodeTexture> {
        if !self.pending(id) {
            return None;
        }
        crate::texture_of(self.states, id)
    }

    /// True if `id` is part of the current evaluation and has not yet been evaluated during
    /// this frame (it will be after this node).
    pub fn pending(&self, id: NodeId) -> bool {
        id != self.node && self.pending.contains(&id)
    }

    /// Current texture of node `id` if it has already been evaluated (current frame or older).
    pub fn node_texture(&self, id: NodeId) -> Option<&NodeTexture> {
        if id == self.node {
            return None;
        }
        crate::texture_of(self.states, id)
    }

    /// Geometry received on the `port` input, BAKED: its deformers are applied (see
    /// [`Geometry::baked`]), so its points are final. Shared: the same input gives the same
    /// `Rc` (the bake is cached on the received geometry).
    pub fn geometry(&self, port: &str) -> Option<&Rc<Geometry>> {
        Some(self.inputs.get(port)?.geometry.as_ref()?.baked_ref())
    }

    /// Geometry received on the `port` input as it is, with its deformers not applied: for the
    /// nodes that do not read the points (instances, material...) or that append a deformer.
    /// Compare with `Rc::ptr_eq` to know whether it changed.
    pub fn geometry_deferred(&self, port: &str) -> Option<&Rc<Geometry>> {
        self.inputs.get(port)?.geometry.as_ref()
    }

    /// Value received on the `port` input: first channel of the upstream node.
    pub fn value(&self, port: &str) -> Option<f32> {
        self.inputs.get(port)?.value
    }

    /// Named channels received on the `port` input (empty if the input is not connected).
    pub fn channels(&self, port: &str) -> &[(String, f32)] {
        self.inputs.get(port).map_or(&[], |e| e.channels.as_slice())
    }

    /// Value of channel `name` received on the `port` input, if it exists.
    pub fn channel(&self, port: &str, name: &str) -> Option<f32> {
        self.channels(port).iter().find(|(n, _)| n == name).map(|(_, v)| *v)
    }

    /// Output texture; readable error if the node has none (no Texture output).
    pub fn output_texture(&self) -> Result<&'a NodeTexture, String> {
        self.output.ok_or_else(|| projekt_i18n::t!("engine.operator.no_texture_output"))
    }

    /// wgpu format of the output (the one to give to pipelines that draw into it).
    pub fn output_format(&self) -> wgpu::TextureFormat {
        self.output.map_or(wgpu::TextureFormat::Rgba16Float, |s| wgpu_format(s.format))
    }

    pub fn sampler(&self) -> &wgpu::Sampler {
        &self.resources.sampler
    }

    /// Fullscreen pipeline cached under `key` (for the node's output format): compiled once
    /// per format, shared between all nodes. `source` is only called on the first request; a
    /// compilation error is cached too.
    pub fn pipeline(
        &mut self,
        key: &str,
        inputs: &[&str],
        source: impl FnOnce() -> String,
    ) -> Result<Rc<FullscreenPipeline>, String> {
        let format = self.output_format();
        let device = self.device;
        self.resources
            .pipelines
            .entry((key.to_string(), format))
            .or_insert_with(|| FullscreenPipeline::compile(device, key, &source(), inputs.len(), format).map(Rc::new))
            .clone()
    }

    /// Fullscreen pipeline cached under `key` whose textures have the given view dimensions
    /// (one per input, in order: `D2Array` for a texture array sampled by layer).
    pub fn pipeline_dims(
        &mut self,
        key: &str,
        dims: &[wgpu::TextureViewDimension],
        source: impl FnOnce() -> String,
    ) -> Result<Rc<FullscreenPipeline>, String> {
        let format = self.output_format();
        let device = self.device;
        self.resources
            .pipelines
            .entry((key.to_string(), format))
            .or_insert_with(|| FullscreenPipeline::compile_dims(device, key, &source(), dims, format).map(Rc::new))
            .clone()
    }

    /// Clears `target` with a color (linear RGBA).
    pub fn clear(&mut self, target: &wgpu::TextureView, c: [f32; 4]) {
        let color = wgpu::Color { r: c[0] as f64, g: c[1] as f64, b: c[2] as f64, a: c[3] as f64 };
        crate::fullscreen::fullscreen_pass(self.encoder, target, color, None);
    }

    /// Draws a fullscreen triangle into `target` with `pipeline`, the given uniforms (`u` in
    /// WGSL) and the textures bound in the order of the pipeline inputs. Several calls in the
    /// same evaluation are possible (multi-pass operators).
    pub fn draw(
        &mut self,
        pipeline: &FullscreenPipeline,
        target: &wgpu::TextureView,
        uniforms: &Uniforms,
        textures: &[&wgpu::TextureView],
    ) {
        let resources = &mut *self.resources;
        let slots = resources.passes.node(self.node);
        pipeline.draw(self.device, self.queue, self.encoder, slots, &resources.sampler, target, uniforms, textures);
    }

    /// Compute pipeline cached under `key`: compiled on the first request (`source` is only
    /// called then), shared between nodes, compilation error included. The resources are in
    /// group 0, at the binding equal to their position in `types`.
    /// A key that depends on user code must contain a fingerprint of it.
    pub fn compute_pipeline(
        &mut self,
        key: &str,
        input: &str,
        types: &[BindingKind],
        source: impl FnOnce() -> String,
    ) -> Result<Rc<ComputePipeline>, String> {
        let device = self.device;
        self.resources
            .pipelines_compute
            .entry(key.to_string())
            .or_insert_with(|| ComputePipeline::compile(device, key, &source(), input, types).map(Rc::new))
            .clone()
    }

    /// Encodes a compute pass of `groups` workgroups.
    pub fn compute(&mut self, pipeline: &ComputePipeline, bindings: &[Binding<'_>], groups: [u32; 3]) {
        let binding = pipeline.bind(self.resources.passes.node(self.node), self.device, self.queue, bindings);
        pipeline.record(self.encoder, &binding, groups);
    }

    /// 3D rendering pipeline cached under `key` (and the format of `config`).
    pub fn pipeline_3d(
        &mut self,
        key: &str,
        config: &Render3dConfig,
        source: impl FnOnce() -> String,
    ) -> Result<Rc<Render3dPipeline>, String> {
        let device = self.device;
        self.resources
            .pipelines_3d
            .entry((key.to_string(), config.format))
            .or_insert_with(|| Render3dPipeline::compile(device, key, &source(), config).map(Rc::new))
            .clone()
    }

    /// Encodes a 3D rendering pass (see [`Render3dPipeline::draw`]).
    pub fn draw_3d(
        &mut self,
        pipeline: &Render3dPipeline,
        target: &Target3d<'_>,
        bindings: &[Binding<'_>],
        draw: &Draw<'_>,
    ) {
        let binding = pipeline.bind(self.resources.passes.node(self.node), self.device, self.queue, bindings);
        pipeline.record(self.encoder, target, &binding, draw);
    }

    /// Creates a work texture (intermediate passes, previous image...), usable as a target and
    /// as a shader input. To be kept in the operator's state.
    pub fn create_texture(&self, width: u32, height: u32, format: TextureFormat) -> NodeTexture {
        crate::create_texture(self.device, width, height, format, "projekt.work")
    }

    /// Creates a texture array of `layers` textures (see [`NodeTextureArray`]). To be kept in
    /// the operator's state.
    pub fn create_texture_array(&self, width: u32, height: u32, layers: u32, format: TextureFormat) -> NodeTextureArray {
        crate::create_texture_array(self.device, width, height, layers, format, "projekt.work_array")
    }
}
