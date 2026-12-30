//! The MCP tools (English names, English descriptions: the descriptions are read by the AI).

use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

use base64::Engine as _;
use projekt_graph::{NodeId, registry};
use rmcp::handler::server::{router::tool::ToolRouter, wrapper::Parameters};
use rmcp::model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig};
use rmcp::schemars::{self, JsonSchema};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::channels::produces_channels;
use crate::commands::{McpCommand, McpNode, McpPort, value_json};
use crate::server::Wakeup;
use crate::{
    BPM_RANGE, DEFAULT_SNAPSHOT_SIZE, Instant, LINK_SLOTS, LinkSlot, LinkSource, MAX_SNAPSHOT_SIZE, MAX_WARMUP, SimulationOptions,
    parse_values, Message, PreviewRequest, Request, Response, SnapshotRequest,
    SubtitleEdit, SubtitlesRequest, TransportAction, TransportRequest,
};

/// Time given to the application to answer (it processes the channel on every frame).
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone)]
pub struct Tools {
    tx: Sender<Message>,
    wakeup: Wakeup,
    tool_router: ToolRouter<Self>,
}

impl Tools {
    pub fn new(tx: Sender<Message>, wakeup: Wakeup) -> Self {
        Self { tx, wakeup, tool_router: Self::tool_router() }
    }

    async fn ask(&self, request: Request) -> Result<Response, String> {
        let (response, rx) = tokio::sync::oneshot::channel();
        self.tx
            .send(Message { request, response })
            .map_err(|_| "the Projekt application is no longer listening".to_string())?;
        // The interface only processes the bridge while it runs: wake it up, even minimized.
        (self.wakeup)();
        match tokio::time::timeout(RESPONSE_TIMEOUT, rx).await {
            Ok(Ok(r)) => Ok(r),
            Ok(Err(_)) => Err("the application dropped the request".to_string()),
            Err(_) => Err("the Projekt application did not answer in time".to_string()),
        }
    }
}

fn json_ok(v: Value) -> CallToolResult {
    CallToolResult::success(vec![ContentBlock::text(serde_json::to_string_pretty(&v).unwrap_or_default())])
}

fn json_error(v: Value) -> CallToolResult {
    let mut r = json_ok(v);
    r.is_error = Some(true);
    r
}

fn text_error(m: impl Into<String>) -> CallToolResult {
    json_error(json!({ "error": m.into() }))
}

fn unexpected() -> CallToolResult {
    text_error("unexpected response from the application")
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ApplyCommandsParams {
    /// Batch of commands, applied together or not at all. Each command has an `op` field naming
    /// the operation: add_node, remove_node, connect, disconnect, set_param, bind_modulation,
    /// unbind_modulation, move_node, resize_node, rename_node, arrange_nodes, group, ungroup, expose_param,
    /// hide_param, capture_preset, update_preset, rename_preset, remove_preset, move_preset, set_cues. Nodes are designated by id, or by the `ref` given to a node (or group)
    /// created earlier in the same batch.
    pub commands: Vec<McpCommand>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ArrangeNodesParams {
    /// Id of the component whose nodes are arranged (absent: the project root).
    pub component: Option<u64>,
    /// Ids of the nodes to arrange, within that level (absent: all the nodes of the level).
    pub nodes: Option<Vec<u64>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Wgsl,
    Glsl,
    /// Material of a 3D object (`geometry.shader_material`): WGSL `fn material(s: Surface) -> vec4<f32>`.
    Material,
    /// Compute shader with a state kept between frames (`texture.compute`): WGSL `fn compute(id: vec3<u32>)`.
    Compute,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreateShaderParams {
    /// Shader language: `wgsl` (function `image(uv, t)`; `p1` to `p16`, `c1`, `c2` and the inputs `a`, `b`, `c`, `d` are
    /// available), `glsl` (GLSL 450 fragment, same names: `iChannel0` to `iChannel3` for the inputs), `material` (WGSL material of a 3D object,
    /// function `material(s: Surface) -> vec4<f32>` returning the base color; `p1` to `p8`, `c1`, `c2` and `emissive` are
    /// available; the node is a Geometry node: connect a geometry to its `geometry` input and its output to a Render 3D)
    /// or `compute` (WGSL compute shader with a persistent state: the contract is under `compute_shader` in
    /// describe_capabilities).
    pub language: Language,
    /// Source code of the shader.
    pub code: String,
    /// Display name of the node.
    pub name: Option<String>,
    /// Position in the editor, `[x, y]`.
    pub position: Option<[f32; 2]>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SnapshotParams {
    /// Id of the node to capture; absent: the image of the output.
    pub node: Option<u64>,
    /// Longest side of the image in pixels (512 by default, 2048 at most).
    pub max_size: Option<u32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct HistoryParams {
    /// Undo (or redo) even if the change comes from the user and not from the MCP.
    pub force: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ChannelsParams {
    /// Ids of the Channels nodes to read; absent: all the Channels nodes of the project.
    pub nodes: Option<Vec<u64>>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SaveParams {
    /// `.projekt` file to save to; absent: the file of the open project.
    pub path: Option<String>,
    /// Allows overwriting an existing file that is not the open project (false by default).
    pub overwrite: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct OpenParams {
    /// `.projekt` file to open in place of the current project (refused if the current project
    /// has unsaved changes).
    pub path: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetPreviewModeParams {
    /// Preview mode: `all` (all nodes in real time), `output` (only outputs and the viewer run,
    /// thumbnails frozen), `hover` (animated thumbnail on hover or selection), `frozen`
    /// (previews frozen, only the outputs run). Absent: mode unchanged.
    pub mode: Option<String>,
    /// Pauses the project animation (`true`) or resumes it (`false`). Absent: unchanged.
    pub pause: Option<bool>,
}

/// Designates a node by its id (see `get_graph`).
#[derive(Debug, Deserialize, JsonSchema)]
pub struct DescribeNodeParams {
    /// Id of the node to describe.
    pub node: u64,
}

/// One setting: a parameter of a node and its value.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct ParamSetting {
    /// Id of the node.
    pub node: u64,
    /// Id of the parameter (see `describe_node`).
    pub param: String,
    /// New value: number, boolean, text, or array of 2 / 3 / 4 numbers (vec2, vec3, color), or a list of [x, y] pairs for a points parameter (normalized image coordinates, origin top left).
    pub value: Value,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SetParamsParams {
    /// Settings applied together, as a single undo step (Ctrl+Z or `undo`).
    /// Example: [{"node": 4, "param": "color", "value": [1, 0, 0.2, 1]}, {"node": 4, "param": "roughness", "value": 0.3}].
    pub settings: Vec<ParamSetting>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct LinkParams {
    /// Output where the link starts, as `id.port` (example: "12.output").
    pub from: String,
    /// Input where the link ends, in the same format (example: "13.input").
    pub to: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GroupNodesParams {
    /// Ids of the nodes to group; they must be at the same level and must not be tied to the
    /// outside by a parameter binding.
    pub nodes: Vec<u64>,
    /// Name of the created component (absent: default name).
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct UngroupParams {
    /// Id of the component to ungroup.
    pub component: u64,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExposeParamParams {
    /// Id of the component that exposes the parameter.
    pub component: u64,
    /// Id of the node contained in the component.
    pub node: u64,
    /// Id of the parameter of that node.
    pub param: String,
    /// Name of the parameter on the component (absent: the default label).
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct OpenExampleParams {
    /// Relative path of the example, as returned by `list_examples` (example: "v3/demo.projekt").
    pub name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SnapshotAtParams {
    /// Id of the node to render; absent: the project output.
    pub node: Option<u64>,
    /// Project time in seconds (0 by default). Exclusive with `position`.
    pub time: Option<f32>,
    /// Position of the Ableton transport in quarter notes, like `--snapshot-position`. Exclusive
    /// with `time`.
    pub position: Option<f64>,
    /// Longest side of the image in pixels (512 by default, 2048 at most).
    pub max_size: Option<u32>,
    /// Tempo of the simulated transport (default: the tempo of the scene, else 120).
    pub bpm: Option<f64>,
    /// Simulated Projekt Link FX slots (stems or values).
    pub link_slots: Option<Vec<LinkSlotParams>>,
    /// Seconds simulated before the instant to replay the state of time-dependent nodes
    /// (default: 4 if the scene has such nodes, else 0; 600 at most).
    pub warmup: Option<f64>,
}

/// One simulated Projekt Link slot: `file` or `values`.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct LinkSlotParams {
    /// Slot, 1 to 16.
    pub slot: u8,
    /// Audio file (stem starting at the beginning of the song) analyzed like the FX plugin, or
    /// `.json` file of values. Relative to the project folder.
    pub file: Option<String>,
    /// Values by channel (bass, mids, treble, level, bass_attack, mids_attack, treble_attack,
    /// rms, peak, macro1 to macro8): a number, or a list of [seconds, value] keys.
    pub values: Option<Map<String, Value>>,
}

/// Checks the simulation parameters of `snapshot_at`.
fn simulation_options(bpm: Option<f64>, slots: Option<Vec<LinkSlotParams>>, warmup: Option<f64>) -> Result<SimulationOptions, String> {
    if bpm.is_some_and(|b| !BPM_RANGE.contains(&b)) {
        return Err("bpm: a tempo between 1 and 999".into());
    }
    if warmup.is_some_and(|w| !(0.0..=MAX_WARMUP).contains(&w)) {
        return Err(format!("warmup: a number of seconds between 0 and {MAX_WARMUP}"));
    }
    let mut link_slots: Vec<LinkSlot> = Vec::new();
    for s in slots.unwrap_or_default() {
        if !(1..=LINK_SLOTS).contains(&s.slot) {
            return Err(format!("link_slots: slot {} is outside 1 to {LINK_SLOTS}", s.slot));
        }
        if link_slots.iter().any(|l| l.slot == s.slot) {
            return Err(format!("link_slots: slot {} is given twice", s.slot));
        }
        let source = match (s.file, s.values) {
            (Some(f), None) if !f.trim().is_empty() => LinkSource::File(f.into()),
            (None, Some(v)) => parse_values(&Value::Object(v)).map_err(|e| e.to_string())?,
            _ => return Err(format!("link_slots: slot {} needs `file` or `values` (not both)", s.slot)),
        };
        link_slots.push(LinkSlot { slot: s.slot, source });
    }
    Ok(SimulationOptions { bpm, link_slots, warmup })
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct TransportParams {
    /// Action: `play` (resume), `pause` (freeze the position) or `seek` (move playback).
    pub action: String,
    /// Position in seconds, required for `seek`.
    pub position: Option<f32>,
    /// Id of the `audio.player` node; absent: the first audio player of the project.
    pub node: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CreatePresetParams {
    /// Name of the preset.
    pub name: String,
    /// Ids of the captured nodes; a component brings its whole content.
    pub nodes: Vec<u64>,
    /// Also add a cue recalling the preset at the end of the cue list, with this fade (seconds).
    pub cue_fade: Option<f32>,
    /// Curve of that cue: `linear` (default), `smooth`, `ease_in` or `ease_out`.
    pub cue_curve: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RecallPresetParams {
    /// What to play: `next` (GO), `previous`, `cue` (with `cue`), or `preset` (with `preset`).
    pub action: String,
    /// Position of the cue in the list, from 0 (action `cue`).
    pub cue: Option<usize>,
    /// Id or exact name of the preset (action `preset`).
    pub preset: Option<Value>,
    /// Fade in seconds for action `preset` (default 0: cut).
    pub fade: Option<f32>,
    /// Curve for action `preset`: `linear` (default), `smooth`, `ease_in` or `ease_out`.
    pub curve: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct PanelsParams {
    /// `list`, `add_panel`, `remove_panel`, `add_widget`, `update_widget` or `remove_widget`.
    pub action: String,
    /// Id or exact name of the panel (all actions but `list` and `add_panel`).
    pub panel: Option<Value>,
    /// Name of the new panel (action `add_panel`).
    pub name: Option<String>,
    /// Number of grid columns of the new panel, 1 to 32 (action `add_panel`, default 8).
    pub columns: Option<u32>,
    /// Id of the widget (actions `update_widget` and `remove_widget`, see `list`).
    pub widget_id: Option<u64>,
    /// The widget (actions `add_widget`, and `update_widget` where it replaces the whole widget).
    pub widget: Option<crate::McpWidget>,
}

/// Change of one phrase of a subtitle file.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct SubtitleEditParams {
    /// Index of the phrase, from 0, as listed by this tool.
    pub index: usize,
    /// New start, in seconds of the file.
    pub start: Option<f64>,
    /// New end, in seconds of the file (after the start).
    pub end: Option<f64>,
    /// New text.
    pub text: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SubtitlesParams {
    /// Id of the `texture.subtitles` node.
    pub node: u64,
    /// Phrases to change (indexes refer to the list before the edit).
    pub edits: Option<Vec<SubtitleEditParams>>,
    /// Shift of every phrase, in seconds (negative: earlier), applied after `edits`.
    pub shift: Option<f64>,
}

/// An object of the scene: a shape placed in space, dressed with a material.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct SceneObject {
    /// Shape: `sphere`, `cube`, `cylinder`, `torus` or `plane`.
    pub shape: String,
    /// Position `[x, y, z]` in the scene (0, 0, 0 by default).
    pub position: Option<[f32; 3]>,
    /// RGB or RGBA color, between 0 and 1 (white by default).
    pub color: Option<Vec<f32>>,
    /// Roughness: 0 glossy, 1 matte.
    pub roughness: Option<f32>,
    /// Emission intensity (0: none; above 1, the object glows and has a halo).
    pub emission: Option<f32>,
}

/// The text parameters of the orbit camera, for `describe_capabilities`.
const CAMERA_HELP: &str = "orbit camera of channels.camera3d (also texture.render3d, texture.relief3d, texture.lidar): azimuth, elevation, distance, fov, target_x, target_y, target_z, roll (degrees around the view axis, -180 to 180; positive turns the image counterclockwise) and rotation (automatic, degrees per second). `path` (channels.camera3d only): JSON text, trajectory on the project time, e.g. [{\"t\": 0, \"azimuth\": 0, \"elevation\": 20, \"distance\": 5, \"fov\": 45, \"target_x\": 0, \"target_y\": 0, \"target_z\": 0, \"roll\": 0, \"i\": \"smooth\"}, {\"t\": 4, \"azimuth\": 90, \"distance\": 3}]; `t` in seconds, `i` (linear, smooth or constant) applies to the segment starting at the key, omitted settings take the parameter defaults, ends are held, azimuth and roll turn the shortest way, rotation still adds to the azimuth; empty: the parameters drive the camera. `views`: JSON text of saved viewpoints [{\"name\": \"Front\", \"azimuth\": 0, ..., \"roll\": 0}], no effect on the render.";

/// The contract of the code of `texture.compute`, for `describe_capabilities`.
const COMPUTE_HELP: &str = "`code` of texture.compute: WGSL that defines fn compute(id: vec3<u32>), without entry point nor binding. Parameter `grid`: 0 = every pass runs for each pixel (id.xy), 1 = for each element of state (id.x, from 0 to count - 1), 2 = first pass over the pixels, the others over the elements (fade the trails, then draw points), 3 = last pass over the pixels, the others over the elements (simulate, then draw). `passes`: 1 to 16 passes per frame. Available names: state (read_write array<vec4<f32>> of `count` elements, kept between frames, zero at the start; its writes are seen by the next pass), previous (texture_2d<f32>, image of the previous frame), output (write with textureStore(output, id.xy, color); a pixel not written keeps its value), a, b, c, d (texture_2d<f32> inputs), smp, sample_texture(tex, uv), channel(i) and channel_count (u32), values of the `channels` input in the order of its channels, p1 to p16 (f32), c1, c2 (vec4<f32>), time, dt (f32, seconds), frame (u32, 0 at the start and after a reset: initialize state there), resolution (vec2<f32>, pixels), pass_index, pass_count, count (u32). Changing the code keeps the state; changing `count` or the output size, or `reset` = true, restarts it from zero. Limits: no barrier nor workgroup memory (use several passes); within a pass the threads run in any order, so do not read elements that others write (keep two halves of state and alternate with frame); 16384 loop iterations per thread and per frame, shared by the passes. Invalid code: error on the node, last image and state kept.";

/// Orbit camera of the scene (3D camera node). Absent values: defaults of the node. A trajectory
/// (`path`) or saved viewpoints (`views`) are set afterwards with `set_params` on the camera node.
#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct SceneCamera {
    /// Azimuth in degrees (-360 to 360).
    pub azimuth: Option<f32>,
    /// Elevation in degrees (-89 to 89).
    pub elevation: Option<f32>,
    /// Distance to the target (0.1 to 100).
    pub distance: Option<f32>,
    /// Field of view in degrees (5 to 120).
    pub fov: Option<f32>,
    /// Aimed point `[x, y, z]`.
    pub target: Option<[f32; 3]>,
    /// Roll around the view axis in degrees (-180 to 180).
    pub roll: Option<f32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SceneParams {
    /// Objects to place in the scene. Many copies of one shape are cheaper with a
    /// `geometry.instances` node than as separate objects.
    pub objects: Vec<SceneObject>,
    /// Camera; absent: default camera.
    pub camera: Option<SceneCamera>,
    /// Adds a white directional light (true by default).
    pub light: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ProjectorsParams {
    /// Id of the texture node to project (its first texture output is split).
    pub source: u64,
    /// Number of projectors, 2 to 8.
    pub count: usize,
    /// `horizontal` (default) or `vertical`.
    pub orientation: Option<String>,
    /// Overlap between neighbours, as a fraction of a projector image (default 0.15, at most 0.5).
    pub overlap: Option<f32>,
    /// Output screen of each projector (default: 1, 2, 3...; 0 means no chosen screen). Its length must equal `count`.
    pub screens: Option<Vec<i32>>,
}

#[tool_router]
impl Tools {
    #[tool(
        name = "describe_capabilities",
        description = "Describes the available node types (ports, parameters, ranges, labels, categories), read from the registry, and the format of the commands accepted by apply_commands."
    )]
    async fn describe_capabilities(&self) -> CallToolResult {
        json_ok(json!({
            "node_types": crate::catalog::node_types(),
            "port_types": ["Texture", "Channels", "Geometry", "Value"],
            "camera_3d": CAMERA_HELP,
            "compute_shader": COMPUTE_HELP,
            "growing_inputs": "a node type with `growing_input` (e.g. \"object\" of texture.render3d) accepts <prefix>N beyond the listed inputs, with no practical limit (object17, object100...)",
            "commands": {
                "add_node": {"kind": "id of a node type", "position": "[x, y]", "name": "optional", "ref": "local name for the following commands of the batch", "params": "{param: value}"},
                "remove_node": {"node": "id or ref"},
                "connect": {"from": {"node": "id or ref", "port": "output"}, "to": {"node": "id or ref", "port": "input"}},
                "disconnect": "same as connect",
                "set_param": {"node": "id or ref", "param": "parameter id", "value": "number, boolean, text, or array of 2/3/4 numbers (vec2/vec3/color), or [[x, y], ...] for a points parameter"},
                "bind_modulation": {"node": "id or ref", "param": "id", "source": "id or ref of a Channels node", "channel": "name", "scale": 1.0, "offset": 0.0, "range": "optional [min, max]"},
                "unbind_modulation": {"node": "id or ref", "param": "id"},
                "set_expression": {"node": "id or ref", "param": "parameter id, or one component: color.r/g/b/a, vec.x/y/z", "expression": "Rhai formula, e.g. sin(time) * 0.5 + ch(\"LFO\", \"value\"). Variables: time, dt, tempo, beats, beat, bar, playing, value (the entered value). ch(\"node name\", \"channel\") reads a Channels node of the same level (\"name#id\" if several have this name). cell(\"table name\", row, \"column\") gives the text of a cell of a channels.table node (rows from 0, header excluded). Functions: those of Rhai, clamp(x, min, max), lerp(from, to, t). Replaces the modulation of the parameter; an error keeps the entered value and is listed in the warnings of get_errors"},
                "remove_expression": {"node": "id or ref", "param": "same key as set_expression"},
                "move_node": {"node": "id or ref", "position": "[x, y]"},
                "resize_node": {"node": "id or ref", "size": "[width, height] of the body in graph units (min 120x68, max 2048x2048), or null for the automatic size"},
                "rename_node": {"node": "id or ref", "name": "text"},
                "arrange_nodes": {"component": "optional component id (root if absent)", "nodes": "optional ids (the whole level if absent)"},
                "group": {"nodes": "ids or refs of the same level", "name": "optional", "ref": "local name for the created component"},
                "ungroup": {"component": "id or ref of a component"},
                "expose_param": {"component": "id or ref", "node": "id or ref of a contained node", "param": "parameter id", "name": "optional"},
                "hide_param": {"component": "id or ref", "name": "exposed name to remove"},
                "capture_preset": {"name": "text", "nodes": "ids or refs (a component brings its content)"},
                "update_preset": {"preset": "preset id: captures the current values of its nodes again"},
                "rename_preset": {"preset": "preset id", "name": "text"},
                "remove_preset": {"preset": "preset id (its cues go too)"},
                "move_preset": {"preset": "preset id", "index": "new position from 0"},
                "set_cues": {"cues": "whole cue list: [{\"preset\": id, \"fade\": seconds, \"curve\": \"linear|smooth|ease_in|ease_out\", \"label\": \"optional\"}]"}
            }
        }))
    }

    #[tool(
        name = "get_graph",
        description = "Returns the current graph as JSON (nodes, links, parameters, bindings, expressions, resolution) and the component currently open in the editor."
    )]
    async fn get_graph(&self) -> CallToolResult {
        match self.ask(Request::Graph).await {
            Ok(Response::Graph(e)) => json_ok(json!({
                "project": e.path,
                "pid": std::process::id(),
                "current_component": e.current_component.map(|c| c.0),
                "can_undo": e.can_undo,
                "can_redo": e.can_redo,
                "graph": e.graph,
            })),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "arrange_nodes",
        description = "Arranges the nodes of a component (or of the root) from left to right following the data flow: columns by depth, an order that limits crossings, spacing based on node sizes. Without `nodes`, arranges the whole level. A single batch, undone by a single undo."
    )]
    async fn arrange_nodes(&self, Parameters(p): Parameters<ArrangeNodesParams>) -> CallToolResult {
        let command = McpCommand::ArrangeNodes {
            component: p.component.map(McpNode::Id),
            nodes: p.nodes.map(|v| v.into_iter().map(McpNode::Id).collect()),
        };
        match self.ask(Request::Apply(vec![command])).await {
            Ok(Response::Apply(Ok(r))) => json_ok(json!({ "applied": true, "revision": r.revision })),
            Ok(Response::Apply(Err(e))) => json_error(json!({ "applied": false, "errors": e })),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "apply_commands",
        description = "Applies an atomic batch of commands: add, remove, connect, disconnect, set a parameter, bind a modulation, group, ungroup, expose or hide a parameter, arrange. The whole batch is validated first: on the slightest error nothing is applied and the errors are listed per command. Returns the created ids (a `ref` given to a node or a group can then be used later in the same batch). The batch is undone by a single undo. Example: {\"commands\": [{\"op\": \"add_node\", \"kind\": \"texture.color\", \"ref\": \"c\"}, {\"op\": \"add_node\", \"kind\": \"output.screen\", \"ref\": \"s\"}, {\"op\": \"connect\", \"from\": {\"node\": \"c\", \"port\": \"output\"}, \"to\": {\"node\": \"s\", \"port\": \"input\"}}]}."
    )]
    async fn apply_commands(&self, Parameters(p): Parameters<ApplyCommandsParams>) -> CallToolResult {
        self.apply(p.commands).await
    }

    #[tool(
        name = "create_shader",
        description = "Creates a shader node (WGSL or GLSL, the WGSL material of a 3D object with language `material`, or a WGSL compute shader with a persistent state with language `compute`) with its code and returns its id, along with the compilation error if any (the node is created even if the code is invalid; fix it with apply_commands and a set_param on `code`)."
    )]
    async fn create_shader(&self, Parameters(p): Parameters<CreateShaderParams>) -> CallToolResult {
        let kind = match p.language {
            Language::Wgsl => "texture.shader",
            Language::Glsl => "texture.glsl",
            Language::Material => "geometry.shader_material",
            Language::Compute => "texture.compute",
        };
        let cmd = McpCommand::AddNode {
            kind: kind.into(),
            position: p.position.unwrap_or_default(),
            name: p.name,
            ref_: None,
            params: [("code".to_string(), Value::String(p.code))].into(),
        };
        let id = match self.ask(Request::Apply(vec![cmd])).await {
            Ok(Response::Apply(Ok(r))) => match r.created_ids.first() {
                Some(c) => c.id,
                None => return unexpected(),
            },
            Ok(Response::Apply(Err(e))) => return json_error(json!({ "created": false, "errors": e })),
            Ok(_) => return unexpected(),
            Err(m) => return text_error(m),
        };
        match self.ask(Request::Errors).await {
            Ok(Response::Errors(r)) => {
                let error = r.errors.iter().find(|e| e.node == id).map(|e| e.message.clone());
                let note = match (&r.note, kind) {
                    (Some(n), _) => Some(n.clone()),
                    (None, "geometry.shader_material") => Some(
                        "the code is compiled once a geometry is connected to the `geometry` input".to_string(),
                    ),
                    _ => None,
                };
                json_ok(json!({ "created": true, "id": id, "error": error, "note": note }))
            }
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "get_errors",
        description = "Lists the errors per node (invalid shader, file not found...), and in `warnings` what does not stop a node (parameter expression in error, missing channel: the entered value is used). Evaluates the graph first if rendering is available."
    )]
    async fn get_errors(&self) -> CallToolResult {
        match self.ask(Request::Errors).await {
            Ok(Response::Errors(r)) => json_ok(json!({ "errors": r.errors, "warnings": r.warnings, "note": r.note })),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "snapshot",
        description = "Captures the texture of a node as a PNG image, or the output if no node is given. `max_size` bounds the longest side (512 by default, 2048 at most)."
    )]
    async fn snapshot(&self, Parameters(p): Parameters<SnapshotParams>) -> CallToolResult {
        let max_size = p.max_size.unwrap_or(DEFAULT_SNAPSHOT_SIZE).clamp(1, MAX_SNAPSHOT_SIZE);
        match self.ask(Request::Snapshot { node: p.node.map(NodeId), max_size }).await {
            Ok(Response::Snapshot(Ok(png))) => {
                let b64 = base64::engine::general_purpose::STANDARD.encode(png);
                CallToolResult::success(vec![ContentBlock::image(b64, "image/png")])
            }
            Ok(Response::Snapshot(Err(m))) => text_error(m),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "undo",
        description = "Undoes the last change of the graph, if it comes from the MCP (a batch of apply_commands is undone at once). Refused if it comes from the user, unless force=true."
    )]
    async fn undo(&self, Parameters(p): Parameters<HistoryParams>) -> CallToolResult {
        self.history(Request::Undo { force: p.force.unwrap_or(false) }).await
    }

    #[tool(
        name = "redo",
        description = "Redoes the last undone change, if it comes from the MCP. Refused if it comes from the user, unless force=true."
    )]
    async fn redo(&self, Parameters(p): Parameters<HistoryParams>) -> CallToolResult {
        self.history(Request::Redo { force: p.force.unwrap_or(false) }).await
    }

    #[tool(
        name = "get_channels",
        description = "Current values of the channels of the Channels nodes (audio.analysis, value.lfo...), as the last rendered frame produced them: node name and name of each channel. All the Channels nodes if `nodes` is absent. Useful to tune audio analysis thresholds."
    )]
    async fn get_channels(&self, Parameters(p): Parameters<ChannelsParams>) -> CallToolResult {
        let nodes = p.nodes.map(|ids| ids.into_iter().map(NodeId).collect());
        match self.ask(Request::Channels { nodes }).await {
            Ok(Response::Channels(Ok(n))) => json_ok(json!({ "nodes": n })),
            Ok(Response::Channels(Err(m))) => text_error(m),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "save_project",
        description = "Saves the open project, to `path` if given (otherwise to the project file). `path` must end with .projekt and its folder must exist. An existing file that is not the open project is only overwritten with overwrite=true. Returns the written file."
    )]
    async fn save_project(&self, Parameters(p): Parameters<SaveParams>) -> CallToolResult {
        let path = p.path.map(PathBuf::from);
        let overwrite = p.overwrite.unwrap_or(false);
        match self.ask(Request::Save { path, overwrite }).await {
            Ok(Response::Path(Ok(c))) => json_ok(json!({ "saved": true, "path": c, "pid": std::process::id() })),
            Ok(Response::Path(Err(m))) => text_error(m),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "open_project",
        description = "Opens a .projekt file in place of the current project. `path` must end with .projekt. Refused if the current project has unsaved changes: save first (save_project)."
    )]
    async fn open_project(&self, Parameters(p): Parameters<OpenParams>) -> CallToolResult {
        match self.ask(Request::Open { path: PathBuf::from(p.path) }).await {
            Ok(Response::Path(Ok(c))) => json_ok(json!({ "opened": true, "path": c, "pid": std::process::id() })),
            Ok(Response::Path(Err(m))) => text_error(m),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "set_preview_mode",
        description = "Sets the preview mode of the nodes (all, output, hover, frozen) and the pause of the project animation. Without parameters, returns the current setting. The mode is remembered in the Projekt configuration. The pause freezes the project time: the output stays displayed."
    )]
    async fn set_preview_mode(&self, Parameters(p): Parameters<SetPreviewModeParams>) -> CallToolResult {
        let request = PreviewRequest { mode: p.mode, pause: p.pause };
        match self.ask(Request::PreviewMode(request)).await {
            Ok(Response::PreviewMode(Ok(e))) => json_ok(json!(e)),
            Ok(Response::PreviewMode(Err(m))) => text_error(m),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "get_ableton",
        description = "Snapshot of the Ableton Live state received by Projekt Link (transport, notes, macros, level), if available."
    )]
    async fn get_ableton(&self) -> CallToolResult {
        match self.ask(Request::Ableton).await {
            Ok(Response::Ableton(Some(v))) => json_ok(json!({ "available": true, "ableton": v })),
            Ok(Response::Ableton(None)) => json_ok(json!({ "available": false })),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "get_performance",
        description = "Real CPU and GPU costs. `cpu` is measured permanently over a sliding window of the last 120 evaluations of the live engine (`window_frames`): `evaluation_ms` ({avg, max}, whole graph evaluation of a frame), `frame_ms` ({avg, max}, whole application frame, interface and painting included, vsync wait excluded; null before the first frame) and `nodes` sorted from the most expensive, each with `avg_ms` (per frame of the window, a frame that reuses the node counting as zero), `max_ms` (longest recomputation) and `recomputed` (frames of the window that recomputed it). While the window is hidden or minimized, only the evaluations asked by the tools are counted and `frame_ms` keeps its last frames. GPU cost measured with wgpu timestamp queries: GPU time of the frame (ms), real frame rate of the output (frames per second, distinct from the interface one) and, per node, GPU time (ms) and share of the frame, sorted from the most to the least expensive. The reading is deferred by one or two frames. `available: false` if the GPU has no timestamp queries. `gpu_memory` estimates the GPU memory held by the engine's textures, in MB (mebibytes, 1 MB = 1048576 bytes): `total_mb` is the sum of the node outputs, their secondary outputs, the memory their operators own (video planes, 3D depth and MSAA buffers) and the free textures kept in the pool; `pool_mb` is the pool part alone; `top_nodes` lists up to 10 nodes, largest first, each with `node` (id), `type`, `name` and `mb`. It is an estimate from texture sizes and formats: geometry and sorting buffers are not counted, and no adapter memory budget is reported."
    )]
    async fn get_performance(&self) -> CallToolResult {
        match self.ask(Request::Performance).await {
            Ok(Response::Performance(Ok(v))) => json_ok(v),
            Ok(Response::Performance(Err(m))) => text_error(m),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "describe_node",
        description = "Describes a node: type, name, parent component; each parameter with its value, default value, bounds, unit, choices, modulation (binding to a channel) and expression (`text`, and `sources`: the nodes it cites, `node` null when missing), `component_modulations` and `component_expressions` holding those of one component; `warning` when an expression or a modulation fails; the inputs and outputs with their links (`id.port`); the error of the node if any; for a Channels node, the current values of its channels; and `details` when the node has more to say: for `texture.camera`, `details.devices` lists the capture devices present (name to write in `device`, system id, and `modes`: the texts accepted by `format`, such as `1920x1080@60 MJPEG`) and `details.info` the current device and mode; for `texture.screen_capture`, `details.sources` lists every screen and window with the exact value to write in `source` (`screen: DP-1`, `window: <title>`), its position and size, and `details.platform_note` the limits of the platform (Wayland); for `texture.image_layers`, `details.layers` lists every layer and group of the PSD file with the exact value to write in `layer` (`Group/Layer`; empty: the merged image); for `audio.analysis` and `audio.player`, `details.sources` lists every source with the exact value to write in `device` (system output, each `output: <name>` captured in loopback, each input of the machine such as a sound card input; for the player, each output), so that an agent can choose a sound card input alone; for `audio.analysis`, `details.ableton` also lists the Projekt Link slots seen and whether each sends its band analysis: `source` 2 with `slot` = that slot analyzes the sound in Ableton (the source to use when Ableton plays through ASIO); for `geometry.import_gltf`, `details.info` lists the mesh, glTF node and material names of the file, to write in `mesh_filter` and `material_filter` (comma-separated, `*` wildcard). Example: {\"node\": 4}."
    )]
    async fn describe_node(&self, Parameters(p): Parameters<DescribeNodeParams>) -> CallToolResult {
        let e = match self.ask(Request::Graph).await {
            Ok(Response::Graph(e)) => e,
            Ok(_) => return unexpected(),
            Err(m) => return text_error(m),
        };
        let g = &e.graph;
        let id = NodeId(p.node);
        let Some(n) = g.node(id) else { return text_error(format!("node {} not found (see get_graph)", p.node)) };
        let def = registry().get(&n.kind);
        let params: Vec<Value> = def
            .map(|d| {
                d.params
                    .iter()
                    .map(|pd| {
                        let value = n.params.get(&pd.id).cloned().unwrap_or_else(|| pd.default.clone());
                        let mut o = json!({
                            "id": pd.id,
                            "label": pd.label,
                            "type": pd.type_,
                            "value": value_json(&value),
                            "default": value_json(&pd.default),
                        });
                        if let Some(min) = pd.min {
                            o["min"] = json!(min);
                        }
                        if let Some(max) = pd.max {
                            o["max"] = json!(max);
                        }
                        if let Some(unit) = &pd.unit {
                            o["unit"] = json!(unit);
                        }
                        if !pd.choices.is_empty() {
                            o["choices"] = json!(pd.choices);
                        }
                        // The value is the path of a file (with these extensions) or a folder.
                        if let Some(path) = &pd.path {
                            o["path"] = json!(path);
                        }
                        if let Some(l) = n.bindings.get(&pd.id) {
                            o["modulation"] = modulation_json(l);
                        }
                        // Colour components bound one by one: `c1.r`, `c1.g`, `c1.b`, `c1.a`.
                        if matches!(pd.type_, projekt_graph::ParamKind::Color) {
                            let components: Map<String, Value> = (0..4)
                                .filter_map(|i| {
                                    let key = projekt_graph::color_component_key(&pd.id, i);
                                    n.bindings.get(&key).map(|l| (key, modulation_json(l)))
                                })
                                .collect();
                            if !components.is_empty() {
                                o["component_modulations"] = Value::Object(components);
                            }
                        }
                        if let Some(e) = n.expressions.get(&pd.id) {
                            o["expression"] = expression_json(g, e);
                        }
                        // Expressions of one component: `c1.r`, `offset.x`...
                        let components: Map<String, Value> = n
                            .expressions
                            .iter()
                            .filter(|(key, _)| matches!(projekt_graph::split_expression_key(key), (p, Some(_)) if p == pd.id))
                            .map(|(key, e)| (key.clone(), expression_json(g, e)))
                            .collect();
                        if !components.is_empty() {
                            o["component_expressions"] = Value::Object(components);
                        }
                        o
                    })
                    .collect()
            })
            .unwrap_or_default();
        let inputs: Vec<Value> = g
            .inputs_of(id)
            .iter()
            .map(|pd| {
                let connected = g
                    .links()
                    .find(|l| l.to.node == id && l.to.port == pd.name)
                    .map(|l| format!("{}.{}", l.from.node.0, l.from.port));
                json!({"name": pd.name, "type": pd.type_, "optional": pd.optional, "connected": connected})
            })
            .collect();
        let outputs: Vec<Value> = g
            .outputs_of(id)
            .iter()
            .map(|pd| {
                let to: Vec<String> = g
                    .links()
                    .filter(|l| l.from.node == id && l.from.port == pd.name)
                    .map(|l| format!("{}.{}", l.to.node.0, l.to.port))
                    .collect();
                json!({"name": pd.name, "type": pd.type_, "connected_to": to})
            })
            .collect();
        let (error, warning, note) = match self.ask(Request::Errors).await {
            Ok(Response::Errors(r)) => {
                let of = |list: Vec<crate::NodeError>| list.into_iter().find(|x| x.node == p.node).map(|x| x.message);
                (of(r.errors), of(r.warnings), r.note)
            }
            Ok(_) => return unexpected(),
            Err(m) => return text_error(m),
        };
        let mut output = json!({
            "id": p.node,
            "kind": n.kind,
            "kind_label": def.map(|d| d.label.clone()),
            "name": n.name,
            "position": n.position,
            "size": n.size,
            "component": n.parent.map(|c| c.0),
            "params": params,
            "inputs": inputs,
            "outputs": outputs,
            "error": error,
        });
        if let Some(note) = note {
            output["note"] = json!(note);
        }
        if let Some(warning) = warning {
            output["warning"] = json!(warning);
        }
        match self.ask(Request::NodeDetails(id)).await {
            Ok(Response::NodeDetails(Some(details))) => output["details"] = details,
            Ok(Response::NodeDetails(None)) => {}
            Ok(_) => return unexpected(),
            Err(m) => return text_error(m),
        }
        if produces_channels(&n.kind) {
            match self.ask(Request::Channels { nodes: Some(vec![id]) }).await {
                Ok(Response::Channels(Ok(v))) => {
                    let channels = v.first().map(|c| c.channels.clone()).unwrap_or_default();
                    output["channels"] = json!(channels);
                }
                Ok(Response::Channels(Err(m))) => output["channels_error"] = json!(m),
                Ok(_) => return unexpected(),
                Err(m) => return text_error(m),
            }
        }
        json_ok(output)
    }

    #[tool(
        name = "set_params",
        description = "Sets several parameters of several nodes at once, as a single undo step (one undo reverts them all). Everything is validated first: a rejected value applies nothing. Example: {\"settings\": [{\"node\": 4, \"param\": \"color\", \"value\": [1, 0, 0.2, 1]}, {\"node\": 9, \"param\": \"speed\", \"value\": 0.5}]}."
    )]
    async fn set_params(&self, Parameters(p): Parameters<SetParamsParams>) -> CallToolResult {
        if p.settings.is_empty() {
            return text_error("no setting given: `settings` must be a non-empty list");
        }
        let commands = p
            .settings
            .into_iter()
            .map(|r| McpCommand::SetParam { node: McpNode::Id(r.node), param: r.param, value: r.value })
            .collect();
        self.apply(commands).await
    }

    #[tool(
        name = "connect",
        description = "Connects an output to an input, without going through apply_commands. Ports are written `id.port`: example {\"from\": \"12.output\", \"to\": \"13.input\"}. Undone by one undo. The types must be compatible (see describe_node)."
    )]
    async fn connect(&self, Parameters(p): Parameters<LinkParams>) -> CallToolResult {
        let (from, to) = match (port_from_text(&p.from), port_from_text(&p.to)) {
            (Ok(from), Ok(to)) => (from, to),
            (Err(m), _) | (_, Err(m)) => return text_error(m),
        };
        self.apply(vec![McpCommand::Connect { from, to }]).await
    }

    #[tool(
        name = "disconnect",
        description = "Removes the link between an output and an input. Same notation as connect: example {\"from\": \"12.output\", \"to\": \"13.input\"}. Undone by one undo."
    )]
    async fn disconnect(&self, Parameters(p): Parameters<LinkParams>) -> CallToolResult {
        let (from, to) = match (port_from_text(&p.from), port_from_text(&p.to)) {
            (Ok(from), Ok(to)) => (from, to),
            (Err(m), _) | (_, Err(m)) => return text_error(m),
        };
        self.apply(vec![McpCommand::Disconnect { from, to }]).await
    }

    #[tool(
        name = "group_nodes",
        description = "Groups nodes of the same level into a new component. The links that leave the selection become ports of the component. Returns the id of the created component (`component`). Undone by one undo. Example: {\"nodes\": [4, 5, 6], \"name\": \"Soft blur\"}."
    )]
    async fn group_nodes(&self, Parameters(p): Parameters<GroupNodesParams>) -> CallToolResult {
        if p.nodes.is_empty() {
            return text_error("no node to group: `nodes` must be a non-empty list");
        }
        let command = McpCommand::Group {
            nodes: p.nodes.into_iter().map(McpNode::Id).collect(),
            name: p.name,
            ref_: None,
        };
        self.apply_with_component(command).await
    }

    #[tool(
        name = "ungroup",
        description = "Ungroups a component: its content goes back to its level and the links that went through its ports are restored. The component disappears. Undone by one undo. Example: {\"component\": 12}."
    )]
    async fn ungroup(&self, Parameters(p): Parameters<UngroupParams>) -> CallToolResult {
        self.apply(vec![McpCommand::Ungroup { component: McpNode::Id(p.component) }]).await
    }

    #[tool(
        name = "expose_param",
        description = "Exposes a parameter of a node contained in a component on the component itself, to set it from the outside. The inner parameter does not change. Example: {\"component\": 12, \"node\": 15, \"param\": \"blur\", \"name\": \"Intensity\"}. Undone by one undo."
    )]
    async fn expose_param(&self, Parameters(p): Parameters<ExposeParamParams>) -> CallToolResult {
        self.apply(vec![McpCommand::ExposeParam {
            component: McpNode::Id(p.component),
            node: McpNode::Id(p.node),
            param: p.param,
            name: p.name,
        }])
        .await
    }

    #[tool(
        name = "list_examples",
        description = "Lists the example projects (.projekt files of the repository examples folder), by relative path, to pass to open_example. Example response: {\"examples\": [\"v3/demo.projekt\", \"corner/...\"]}."
    )]
    async fn list_examples(&self) -> CallToolResult {
        let folder = match self.examples_folder().await {
            Ok(d) => d,
            Err(r) => return r,
        };
        let mut examples = Vec::new();
        collect_examples(&folder, &folder, &mut examples);
        examples.sort();
        json_ok(json!({ "folder": folder, "examples": examples }))
    }

    #[tool(
        name = "open_example",
        description = "Opens an example project in place of the current project (refused if it has unsaved changes). `name` is the relative path given by list_examples, example: {\"name\": \"v3/demo.projekt\"}."
    )]
    async fn open_example(&self, Parameters(p): Parameters<OpenExampleParams>) -> CallToolResult {
        let folder = match self.examples_folder().await {
            Ok(d) => d,
            Err(r) => return r,
        };
        let relative = Path::new(&p.name);
        if relative.components().any(|c| !matches!(c, Component::Normal(_))) {
            return text_error(format!("name refused: {} must be a relative path under the examples (see list_examples)", p.name));
        }
        let path = folder.join(relative);
        if !path.is_file() {
            return text_error(format!("example not found: {} (see list_examples)", p.name));
        }
        match self.ask(Request::Open { path }).await {
            Ok(Response::Path(Ok(c))) => json_ok(json!({
                "opened": true, "example": p.name, "path": c, "pid": std::process::id()
            })),
            Ok(Response::Path(Err(m))) => text_error(m),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "snapshot_at",
        description = "PNG image of the output (or of a node) at a given instant: `time` in project seconds, or `position` in quarter notes of the Ableton transport (like --snapshot-position). `bpm` sets the simulated tempo (default: the tempo of the scene, else 120). `link_slots` simulates Projekt Link FX slots, from a stem (`file`) or from `values`. `warmup` (seconds) replays the state of particles, feedback, smoothing and springs before the instant (default: 4 if the scene has such nodes; the cost is 30 evaluations per second of warmup). The render is done apart: it changes neither the display, nor playback, nor the state of the visible nodes. Examples: {\"time\": 12.5}, {\"position\": 32, \"node\": 7, \"max_size\": 1024}, {\"position\": 236, \"bpm\": 183, \"warmup\": 8, \"link_slots\": [{\"slot\": 5, \"file\": \"stems/LOWs.wav\"}, {\"slot\": 1, \"values\": {\"bass_attack\": 1}}]}."
    )]
    async fn snapshot_at(&self, Parameters(p): Parameters<SnapshotAtParams>) -> CallToolResult {
        let instant = match (p.time, p.position) {
            (Some(_), Some(_)) => return text_error("give `time` or `position`, not both"),
            (Some(t), None) if t.is_finite() && t >= 0.0 => Instant::Time(t),
            (None, Some(q)) if q.is_finite() && q >= 0.0 => Instant::Position(q),
            (None, None) => Instant::Time(0.0),
            _ => return text_error("time (seconds) or position (quarter notes): a number greater than or equal to 0"),
        };
        let max_size = p.max_size.unwrap_or(DEFAULT_SNAPSHOT_SIZE).clamp(1, MAX_SNAPSHOT_SIZE);
        let options = match simulation_options(p.bpm, p.link_slots, p.warmup) {
            Ok(o) => o,
            Err(m) => return text_error(m),
        };
        let request = SnapshotRequest { node: p.node.map(NodeId), instant, max_size, options };
        match self.ask(Request::SnapshotAt(request)).await {
            Ok(Response::SnapshotAt(Ok(png))) => {
                let b64 = base64::engine::general_purpose::STANDARD.encode(png);
                CallToolResult::success(vec![ContentBlock::image(b64, "image/png")])
            }
            Ok(Response::SnapshotAt(Err(m))) => text_error(m),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "transport",
        description = "Controls the transport of an audio player (audio.player node): `play` (resume), `pause` (freeze the position), `seek` (move playback to `position`, in seconds). Absent `node`: the first audio player of the project. Examples: {\"action\": \"pause\"}, {\"action\": \"seek\", \"position\": 42.5, \"node\": 3}. Positions can then be read in get_channels (channels `position` and `duration`)."
    )]
    async fn transport(&self, Parameters(p): Parameters<TransportParams>) -> CallToolResult {
        let action = match p.action.as_str() {
            "play" => TransportAction::Play,
            "pause" => TransportAction::Pause,
            "seek" => TransportAction::Seek,
            other => return text_error(format!("unknown action \"{other}\": play, pause or seek")),
        };
        let position = match (action, p.position) {
            (TransportAction::Seek, None) => return text_error("seek expects `position`, in seconds"),
            (_, Some(x)) if !x.is_finite() || x < 0.0 => return text_error("`position`: a number greater than or equal to 0, in seconds"),
            (_, x) => x,
        };
        let graph = match self.ask(Request::Graph).await {
            Ok(Response::Graph(e)) => e.graph,
            Ok(_) => return unexpected(),
            Err(m) => return text_error(m),
        };
        let node = match p.node {
            Some(id) => match graph.node(NodeId(id)) {
                Some(n) if n.kind == "audio.player" => NodeId(id),
                Some(n) => return text_error(format!("node {id} is a {} and not an audio player", n.kind)),
                None => return text_error(format!("node {id} not found (see get_graph)")),
            },
            None => match graph.nodes().find(|n| n.kind == "audio.player") {
                Some(n) => n.id,
                None => return text_error("no audio player (audio.player) in the project"),
            },
        };
        match self.ask(Request::Transport(TransportRequest { node, action, position })).await {
            Ok(Response::Transport(Ok(v))) => json_ok(v),
            Ok(Response::Transport(Err(m))) => text_error(m),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "subtitles",
        description = "Reads or retimes the phrases of a texture.subtitles node (times in seconds of the .srt/.lrc file, i.e. before the node's `offset`). Without `edits` and `shift` it only lists the phrases: {\"node\": 5}. With them, the file is rewritten (format and UTF-8 kept, a .bak copy made before the first rewrite) and the node reloads it: {\"node\": 5, \"edits\": [{\"index\": 2, \"start\": 12.4, \"end\": 14.1}], \"shift\": 0.08}. The request is refused as a whole on an unknown index, a negative time, an end not after the start or an empty text, and when the file is not UTF-8 or changed on disk since it was read. The answer gives `shift_applied` (the shift really applied, less than asked when a phrase would start before 0) and `warnings` (what the rewrite does not keep exactly, e.g. LRC phrases that overlap the next one, or SRT blocks skipped at reading: no `-->` time line, end not after start, no text). The change is made on the file, not in the project history: undo does not revert it (restore the .bak)."
    )]
    async fn subtitles(&self, Parameters(p): Parameters<SubtitlesParams>) -> CallToolResult {
        let node = NodeId(p.node);
        let graph = match self.ask(Request::Graph).await {
            Ok(Response::Graph(e)) => e.graph,
            Ok(_) => return unexpected(),
            Err(m) => return text_error(m),
        };
        match graph.node(node) {
            Some(n) if n.kind == "texture.subtitles" => {}
            Some(n) => return text_error(format!("node {} is a {} and not a subtitles node (texture.subtitles)", p.node, n.kind)),
            None => return text_error(format!("node {} not found (see get_graph)", p.node)),
        }
        let edits = p
            .edits
            .unwrap_or_default()
            .into_iter()
            .map(|e| SubtitleEdit { index: e.index, start: e.start, end: e.end, text: e.text })
            .collect();
        match self.ask(Request::Subtitles(SubtitlesRequest { node, edits, shift: p.shift })).await {
            Ok(Response::Subtitles(Ok(v))) => json_ok(v),
            Ok(Response::Subtitles(Err(m))) => text_error(m),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "list_presets",
        description = "Lists the presets (named snapshots of parameter values: id, name, component, captured node ids, value count) and the cue list (index, preset, fade in seconds, curve) of the project. Presets are created with create_preset, edited with apply_commands (capture_preset, update_preset, rename_preset, remove_preset, move_preset, set_cues) and played with recall_preset."
    )]
    async fn list_presets(&self) -> CallToolResult {
        match self.ask(Request::Graph).await {
            Ok(Response::Graph(e)) => json_ok(crate::presets_json(&e.graph)),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "panels",
        description = "Control panels: pages of widgets (faders, knobs, buttons, toggles, XY pads, preset pads, cue GO and back buttons, labels) laid out on a grid, to drive the project live without the node editor. Each change is one undoable step. Actions: {\"action\": \"list\"} (panels, widgets, and for each widget `target_status`: `present`, `none`, or `missing` when its node, parameter or preset was removed: the widget stays in place and can be rebound or removed); {\"action\": \"add_panel\", \"name\": \"Live\", \"columns\": 8}; {\"action\": \"remove_panel\", \"panel\": \"Live\"} (id or name); {\"action\": \"add_widget\", \"panel\": 1, \"widget\": {\"kind\": \"fader\", \"label\": \"Speed\", \"cell\": [0, 0], \"span\": [1, 3], \"target\": {\"node\": 4, \"param\": \"speed\"}}}; {\"action\": \"update_widget\", \"panel\": 1, \"widget_id\": 2, \"widget\": {...}} (the given widget REPLACES the whole widget: send every field you keep, as read from `list`); {\"action\": \"remove_widget\", \"panel\": 1, \"widget_id\": 2}. Widget kinds: fader, fader_horizontal, knob, button (momentary: 1 while held), toggle, xy (a Vec2 parameter), preset_pad (target {\"preset\": id}), cue_go, cue_back, label. Controls target {\"node\", \"param\", \"component\"?} (component 0 to 3 picks one value of a vector or color). `midi` {\"device\"?, \"channel\": 1 to 16, \"kind\": \"cc\" or \"note\", \"number\": 0 to 127} fires a pad or a GO from a controller. A widget must fit in the panel's columns (cell x + span width <= columns); widgets may overlap."
    )]
    async fn panels(&self, Parameters(p): Parameters<PanelsParams>) -> CallToolResult {
        let graph = match self.ask(Request::Graph).await {
            Ok(Response::Graph(e)) => e.graph,
            Ok(_) => return unexpected(),
            Err(m) => return text_error(m),
        };
        if p.action == "list" {
            return json_ok(crate::panels_json(&graph));
        }
        if p.action == "add_panel" {
            let Some(name) = p.name else { return text_error("action `add_panel` expects `name`") };
            let id = graph.next_panel_id();
            let columns = p.columns.unwrap_or(8);
            return match self.ask(Request::Apply(vec![McpCommand::AddPanel { name, columns }])).await {
                Ok(Response::Apply(Ok(r))) => json_ok(json!({ "applied": true, "panel": id.0, "revision": r.revision })),
                Ok(Response::Apply(Err(e))) => json_error(json!({ "applied": false, "errors": e })),
                Ok(_) => unexpected(),
                Err(m) => text_error(m),
            };
        }
        let found = match &p.panel {
            Some(Value::Number(n)) => n.as_u64().and_then(|id| graph.panel(projekt_graph::PanelId(id))),
            Some(Value::String(name)) => graph.panels().iter().find(|x| x.name == *name),
            _ => return text_error("this action expects `panel`, an id or a name (see action `list`)"),
        };
        let Some(panel) = found else { return text_error("panel not found (see action `list`)") };
        let panel = panel.id.0;
        let widget_id = p.widget_id;
        let command = match p.action.as_str() {
            "remove_panel" => McpCommand::RemovePanel { panel },
            "add_widget" => match p.widget {
                Some(widget) => McpCommand::AddWidget { panel, widget },
                None => return text_error("action `add_widget` expects `widget`"),
            },
            "update_widget" => match (widget_id, p.widget) {
                (Some(id), Some(widget)) => McpCommand::UpdateWidget { panel, id, widget },
                _ => return text_error("action `update_widget` expects `widget_id` and `widget`"),
            },
            "remove_widget" => match widget_id {
                Some(id) => McpCommand::RemoveWidget { panel, id },
                None => return text_error("action `remove_widget` expects `widget_id`"),
            },
            other => {
                return text_error(format!(
                    "unknown action \"{other}\": list, add_panel, remove_panel, add_widget, update_widget or remove_widget"
                ));
            }
        };
        let new_widget = graph.next_widget_id();
        let adds_widget = matches!(command, McpCommand::AddWidget { .. });
        match self.ask(Request::Apply(vec![command])).await {
            Ok(Response::Apply(Ok(r))) => {
                let mut v = json!({ "applied": true, "revision": r.revision });
                if adds_widget {
                    v["widget_id"] = json!(new_widget.0);
                }
                json_ok(v)
            }
            Ok(Response::Apply(Err(e))) => json_error(json!({ "applied": false, "errors": e })),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "create_preset",
        description = "Captures the current parameter values of nodes as a new preset (a component brings all the nodes it contains), optionally adding a cue that recalls it at the end of the cue list. One undoable step. Example: {\"name\": \"Calme\", \"nodes\": [4, 7], \"cue_fade\": 3, \"cue_curve\": \"smooth\"}. Returns the id of the preset."
    )]
    async fn create_preset(&self, Parameters(p): Parameters<CreatePresetParams>) -> CallToolResult {
        let graph = match self.ask(Request::Graph).await {
            Ok(Response::Graph(e)) => e.graph,
            Ok(_) => return unexpected(),
            Err(m) => return text_error(m),
        };
        let id = graph.show().next_preset_id();
        let mut commands = vec![McpCommand::CapturePreset { name: p.name, nodes: p.nodes.into_iter().map(McpNode::Id).collect() }];
        if p.cue_fade.is_some() || p.cue_curve.is_some() {
            let mut cues: Vec<crate::McpCue> = graph
                .show()
                .cues()
                .iter()
                .map(|c| crate::McpCue { preset: c.preset.0, fade: c.fade, curve: Some(c.curve.name().to_string()), label: c.label.clone() })
                .collect();
            cues.push(crate::McpCue { preset: id.0, fade: p.cue_fade.unwrap_or(0.0), curve: p.cue_curve, label: String::new() });
            commands.push(McpCommand::SetCues { cues });
        }
        match self.ask(Request::Apply(commands)).await {
            Ok(Response::Apply(Ok(r))) => json_ok(json!({ "applied": true, "preset": id.0, "revision": r.revision })),
            Ok(Response::Apply(Err(e))) => json_error(json!({ "applied": false, "errors": e })),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "recall_preset",
        description = "Plays the cue list or recalls a preset, with its fade: numbers, vectors, colors and point lists of the same length move from their current value to the preset's, integers, toggles and texts switch at mid-fade (point lists of different lengths, at the end). The target values are written at once as one undoable step (undo also stops the fade). Actions: {\"action\": \"next\"} (GO), {\"action\": \"previous\"}, {\"action\": \"cue\", \"cue\": 2}, {\"action\": \"preset\", \"preset\": \"Calme\", \"fade\": 4, \"curve\": \"smooth\"} (a preset outside the cue list, by id or name)."
    )]
    async fn recall_preset(&self, Parameters(p): Parameters<RecallPresetParams>) -> CallToolResult {
        let request = match p.action.as_str() {
            "next" => crate::CueRequest::Next,
            "previous" => crate::CueRequest::Previous,
            "cue" => match p.cue {
                Some(i) => crate::CueRequest::Go(i),
                None => return text_error("action `cue` expects `cue`, the position of the cue from 0"),
            },
            "preset" => {
                let graph = match self.ask(Request::Graph).await {
                    Ok(Response::Graph(e)) => e.graph,
                    Ok(_) => return unexpected(),
                    Err(m) => return text_error(m),
                };
                let show = graph.show();
                let found = match &p.preset {
                    Some(Value::Number(n)) => n.as_u64().and_then(|id| show.preset(projekt_graph::PresetId(id))),
                    Some(Value::String(name)) => show.preset_named(name),
                    _ => return text_error("action `preset` expects `preset`, an id or a name (see list_presets)"),
                };
                let Some(preset) = found else { return text_error("preset not found (see list_presets)") };
                let curve = match crate::curve_of(p.curve.as_deref()) {
                    Ok(c) => c,
                    Err(m) => return text_error(m),
                };
                let fade = p.fade.unwrap_or(0.0);
                if !fade.is_finite() || !(0.0..=projekt_graph::Cue::FADE_MAX).contains(&fade) {
                    return text_error(format!("`fade`: from 0 to {} seconds", projekt_graph::Cue::FADE_MAX));
                }
                crate::CueRequest::Recall { preset: preset.id, fade, curve }
            }
            other => return text_error(format!("unknown action \"{other}\": next, previous, cue or preset")),
        };
        match self.ask(Request::Cue(request)).await {
            Ok(Response::Cue(Ok(v))) => json_ok(v),
            Ok(Response::Cue(Err(m))) => text_error(m),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "projectors",
        description = "Multi-projector assistant: from a texture node, builds in one go a \"Projectors\" component with, for each of `count` projectors (2 to 8) side by side with an overlap, a texture.crop (its slice of the big image), a texture.edge_blend (fade on the inner sides only), a texture.grid_warp (3x3, for alignment) and an output.screen on the chosen screen. A single batch, undone by one undo. Returns the component id and the id of each projector's nodes. Example: {\"source\": 3, \"count\": 2, \"overlap\": 0.15, \"screens\": [1, 2]}."
    )]
    async fn projectors(&self, Parameters(p): Parameters<ProjectorsParams>) -> CallToolResult {
        match build_projectors(&p) {
            Ok(commands) => match self.ask(Request::Apply(commands)).await {
                Ok(Response::Apply(Ok(r))) => {
                    let id = |name: &str| r.created_ids.iter().find(|c| c.ref_.as_deref() == Some(name)).map(|c| c.id);
                    let chains: Vec<Value> = (0..p.count)
                        .map(|i| {
                            json!({
                                "crop": id(&format!("crop{i}")),
                                "edge_blend": id(&format!("blend{i}")),
                                "grid_warp": id(&format!("warp{i}")),
                                "output": id(&format!("screen{i}")),
                            })
                        })
                        .collect();
                    json_ok(json!({"applied": true, "component": id("component"), "projectors": chains, "revision": r.revision}))
                }
                Ok(Response::Apply(Err(e))) => json_error(json!({ "applied": false, "errors": e })),
                Ok(_) => unexpected(),
                Err(m) => text_error(m),
            },
            Err(m) => text_error(m),
        }
    }

    #[tool(
        name = "create_scene_3d",
        description = "Creates a typical 3D scene in one go: a 3D render connected to the output, a 3D camera, a directional light (unless `light: false`), and for each object a shape, a Transform (position) and a Material (color, roughness, emission) plugged into the render. A single batch, undone by one undo. Returns the created ids. Example: {\"objects\": [{\"shape\": \"sphere\", \"color\": [1, 0.6, 0.2], \"emission\": 2}, {\"shape\": \"cube\", \"position\": [2.5, 0, 0]}], \"camera\": {\"azimuth\": 40, \"elevation\": 15, \"distance\": 6}}."
    )]
    async fn create_scene_3d(&self, Parameters(p): Parameters<SceneParams>) -> CallToolResult {
        match build_scene(&p) {
            Ok(commands) => {
                match self.ask(Request::Apply(commands)).await {
                    Ok(Response::Apply(Ok(r))) => {
                        let id = |name: &str| r.created_ids.iter().find(|c| c.ref_.as_deref() == Some(name)).map(|c| c.id);
                        let objects: Vec<Value> = (0..p.objects.len())
                            .map(|i| {
                                json!({
                                    "shape": id(&format!("shape{i}")),
                                    "transform": id(&format!("transform{i}")),
                                    "material": id(&format!("material{i}")),
                                })
                            })
                            .collect();
                        json_ok(json!({
                            "applied": true,
                            "render": id("render"),
                            "output": id("screen"),
                            "camera": id("camera"),
                            "light": id("light"),
                            "objects": objects,
                            "revision": r.revision,
                        }))
                    }
                    Ok(Response::Apply(Err(e))) => json_error(json!({ "applied": false, "errors": e })),
                    Ok(_) => unexpected(),
                    Err(m) => text_error(m),
                }
            }
            Err(m) => text_error(m),
        }
    }
}

impl Tools {
    /// Applies a batch and returns the same format as `apply_commands`.
    async fn apply(&self, commands: Vec<McpCommand>) -> CallToolResult {
        match self.ask(Request::Apply(commands)).await {
            Ok(Response::Apply(Ok(r))) => json_ok(json!({
                "applied": true, "created_ids": r.created_ids, "revision": r.revision
            })),
            Ok(Response::Apply(Err(e))) => json_error(json!({ "applied": false, "errors": e })),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    /// Applies a command that creates a component: returns its id in `component`.
    async fn apply_with_component(&self, command: McpCommand) -> CallToolResult {
        match self.ask(Request::Apply(vec![command])).await {
            Ok(Response::Apply(Ok(r))) => json_ok(json!({
                "applied": true,
                "component": r.created_ids.first().map(|c| c.id),
                "created_ids": r.created_ids,
                "revision": r.revision,
            })),
            Ok(Response::Apply(Err(e))) => json_error(json!({ "applied": false, "errors": e })),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }

    /// Folder of the examples, or the error to return to the client.
    async fn examples_folder(&self) -> Result<PathBuf, CallToolResult> {
        match self.ask(Request::Examples).await {
            Ok(Response::Examples(Some(d))) => Ok(d),
            Ok(Response::Examples(None)) => Err(text_error("no examples folder reachable from this Projekt instance")),
            Ok(_) => Err(unexpected()),
            Err(m) => Err(text_error(m)),
        }
    }

    async fn history(&self, request: Request) -> CallToolResult {
        match self.ask(request).await {
            Ok(Response::History(Ok(r))) => json_ok(json!(r)),
            Ok(Response::History(Err(m))) => text_error(m),
            Ok(_) => unexpected(),
            Err(m) => text_error(m),
        }
    }
}

/// Port designated by `id.port` (example: "12.output"). The node must be an id.
fn port_from_text(s: &str) -> Result<McpPort, String> {
    let (node, port) = s
        .trim()
        .rsplit_once('.')
        .ok_or_else(|| format!("port \"{s}\": write id.port, for example 12.output"))?;
    let id: u64 = node
        .trim()
        .parse()
        .map_err(|_| format!("port \"{s}\": the node must be a numeric id (see get_graph)"))?;
    if port.trim().is_empty() {
        return Err(format!("port \"{s}\": the port name is missing after the dot"));
    }
    Ok(McpPort { node: McpNode::Id(id), port: port.trim().to_string() })
}

/// `.projekt` files under `folder`, by path relative to `root` (with `/`).
fn collect_examples(root: &Path, folder: &Path, output: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_examples(root, &path, output);
        } else if path.extension().is_some_and(|e| e == "projekt")
            && let Ok(rel) = path.strip_prefix(root)
        {
            output.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// Geometry node type for a shape of `create_scene_3d`.
fn shape_kind(shape: &str) -> Result<&'static str, String> {
    Ok(match shape {
        "sphere" => "geometry.sphere",
        "cube" => "geometry.cube",
        "cylinder" => "geometry.cylinder",
        "torus" => "geometry.torus",
        "plane" => "geometry.plane",
        other => return Err(format!("unknown shape \"{other}\": sphere, cube, cylinder, torus or plane")),
    })
}

/// RGB or RGBA color (alpha 1 by default): the material expects four numbers.
fn color4(c: &[f32]) -> Result<[f32; 4], String> {
    match c {
        [r, g, b] => Ok([*r, *g, *b, 1.0]),
        [r, g, b, a] => Ok([*r, *g, *b, *a]),
        _ => Err("color: 3 or 4 numbers (RGB or RGBA, between 0 and 1)".into()),
    }
}

/// Number of object inputs the 3D render node accepts (`object1`...): bounded by memory in
/// practice.
const MAX_SCENE_OBJECTS: usize = projekt_graph::MAX_NUMBERED_INPUTS as usize;

fn add(kind: &str, ref_name: &str, position: [f32; 2], params: Vec<(&str, Value)>) -> McpCommand {
    McpCommand::AddNode {
        kind: kind.into(),
        position,
        name: None,
        ref_: Some(ref_name.into()),
        params: params.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
    }
}

fn connect(from: &str, from_port: &str, to: &str, to_port: &str) -> McpCommand {
    McpCommand::Connect {
        from: McpPort { node: McpNode::Ref(from.into()), port: from_port.into() },
        to: McpPort { node: McpNode::Ref(to.into()), port: to_port.into() },
    }
}

/// Batch of commands of a typical 3D scene (see `create_scene_3d`). The nodes carry a `ref`
/// (`render`, `screen`, `camera`, `light`, `shape{i}`, `transform{i}`, `material{i}`) for the response.
fn build_scene(p: &SceneParams) -> Result<Vec<McpCommand>, String> {
    if p.objects.len() > MAX_SCENE_OBJECTS {
        return Err(format!("too many objects: {MAX_SCENE_OBJECTS} at most in a scene (got {})", p.objects.len()));
    }
    let mut cmds = vec![
        add("texture.render3d", "render", [720.0, 0.0], vec![]),
        add("output.screen", "screen", [960.0, 0.0], vec![]),
        connect("render", "output", "screen", "input"),
    ];
    let mut cam: Vec<(&str, Value)> = vec![];
    if let Some(c) = &p.camera {
        for (name, value) in [("azimuth", c.azimuth), ("elevation", c.elevation), ("distance", c.distance), ("fov", c.fov), ("roll", c.roll)] {
            if let Some(v) = value {
                cam.push((name, json!(v)));
            }
        }
        if let Some(t) = c.target {
            cam.push(("target_x", json!(t[0])));
            cam.push(("target_y", json!(t[1])));
            cam.push(("target_z", json!(t[2])));
        }
    }
    cmds.push(add("channels.camera3d", "camera", [720.0, 300.0], cam));
    cmds.push(connect("camera", "output", "render", "camera"));
    if p.light.unwrap_or(true) {
        cmds.push(add("geometry.light", "light", [720.0, 520.0], vec![]));
        cmds.push(connect("light", "output", "render", "light1"));
    }
    for (i, o) in p.objects.iter().enumerate() {
        let kind = shape_kind(&o.shape)?;
        let y = 220.0 * i as f32;
        let (shape, transform, material) = (format!("shape{i}"), format!("transform{i}"), format!("material{i}"));
        let t = o.position.unwrap_or([0.0; 3]);
        let mut params: Vec<(&str, Value)> = vec![
            ("position_x", json!(t[0])),
            ("position_y", json!(t[1])),
            ("position_z", json!(t[2])),
        ];
        let mut material_params: Vec<(&str, Value)> = vec![];
        if let Some(c) = &o.color {
            material_params.push(("color", json!(color4(c)?)));
        }
        if let Some(r) = o.roughness {
            material_params.push(("roughness", json!(r)));
        }
        if let Some(e) = o.emission {
            material_params.push(("emission_intensity", json!(e)));
        }
        cmds.push(add(kind, &shape, [0.0, y], vec![]));
        cmds.push(add("geometry.transform", &transform, [240.0, y], std::mem::take(&mut params)));
        cmds.push(add("geometry.material", &material, [480.0, y], material_params));
        cmds.push(connect(&shape, "output", &transform, "input"));
        cmds.push(connect(&transform, "output", &material, "geometry"));
        cmds.push(connect(&material, "output", "render", &format!("object{}", i + 1)));
    }
    Ok(cmds)
}

/// Batch of commands of the multi-projector chain (see `projectors`): the nodes carry a `ref`
/// (`crop{i}`, `blend{i}`, `warp{i}`, `screen{i}`, `component`).
fn build_projectors(p: &ProjectorsParams) -> Result<Vec<McpCommand>, String> {
    use projekt_graph::projectors::{DEFAULT_OVERLAP, Orientation, slices};
    let orientation = match p.orientation.as_deref() {
        None => Orientation::Horizontal,
        Some(s) => Orientation::parse(s).ok_or_else(|| format!("unknown orientation: {s} (horizontal or vertical)"))?,
    };
    let tiles = slices(p.count, p.overlap.unwrap_or(DEFAULT_OVERLAP), orientation)?;
    let screens = match &p.screens {
        Some(s) if s.len() != p.count => return Err(format!("screens must list {} screens (got {})", p.count, s.len())),
        Some(s) => s.clone(),
        None => (1..=p.count as i32).collect(),
    };
    let source = McpNode::Id(p.source);
    let link = |from: McpNode, to: &str| McpCommand::Connect {
        from: McpPort { node: from, port: "output".into() },
        to: McpPort { node: McpNode::Ref(to.into()), port: "input".into() },
    };
    let sides = |v: [f32; 4]| ["left", "right", "top", "bottom"].into_iter().zip(v).map(|(k, x)| (k, json!(x))).collect::<Vec<_>>();
    let mut cmds = Vec::new();
    let mut refs = Vec::new();
    for (i, (tile, screen)) in tiles.iter().zip(&screens).enumerate() {
        let n = i + 1;
        let y = 200.0 * i as f32;
        let (crop, blend, warp, out) = (format!("crop{i}"), format!("blend{i}"), format!("warp{i}"), format!("screen{i}"));
        for (kind, r, x, name, params) in [
            ("texture.crop", &crop, 0.0, projekt_i18n::t!("projectors.crop_name", n = n), sides(tile.crop)),
            ("texture.edge_blend", &blend, 280.0, projekt_i18n::t!("projectors.blend_name", n = n), sides(tile.blend)),
            ("texture.grid_warp", &warp, 560.0, projekt_i18n::t!("projectors.warp_name", n = n), vec![]),
            ("output.screen", &out, 840.0, projekt_i18n::t!("projectors.screen_name", n = n), vec![("screen", json!(screen))]),
        ] {
            cmds.push(McpCommand::AddNode {
                kind: kind.into(),
                position: [x, y],
                name: Some(name),
                ref_: Some(r.clone()),
                params: params.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
            });
            refs.push(McpNode::Ref(r.clone()));
        }
        cmds.push(link(source.clone(), &crop));
        cmds.push(link(McpNode::Ref(crop), &blend));
        cmds.push(link(McpNode::Ref(blend), &warp));
        cmds.push(link(McpNode::Ref(warp), &out));
    }
    cmds.push(McpCommand::Group { nodes: refs, name: Some(projekt_i18n::t!("projectors.component_name")), ref_: Some("component".into()) });
    Ok(cmds)
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Tools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Projekt MCP server: read the graph (get_graph, describe_node, describe_capabilities), change it \
             (apply_commands for an atomic batch; set_params, connect, disconnect, group_nodes, ungroup, expose_param, \
             create_scene_3d, arrange_nodes, create_shader), check the result (get_errors, snapshot, snapshot_at, \
             get_channels, get_performance), drive the transport of an audio player (transport), undo (undo and redo \
             only revert the MCP's own changes unless force is set) and save or open projects (save_project, \
             open_project, list_examples, open_example for the bundled examples). Every change goes through the \
             editor history, so the user sees it and can undo it with Ctrl+Z.",
        )
    }
}

/// JSON of the expression of a parameter: its text, and the node behind each cited name.
fn expression_json(g: &projekt_graph::Graph, e: &projekt_graph::Expression) -> Value {
    let cited = projekt_graph::expression::citations(&e.text).unwrap_or_default();
    let sources: Vec<Value> = cited
        .iter()
        .zip(&e.sources)
        .map(|(c, s)| json!({ "name": c.name, "node": s.filter(|s| g.node(*s).is_some()).map(|s| s.0) }))
        .collect();
    json!({ "text": e.text, "sources": sources })
}

/// JSON of a modulation (binding to a channel) of a parameter.
fn modulation_json(l: &projekt_graph::Binding) -> Value {
    json!({
        "source": l.source.0,
        "channel": l.channel,
        "scale": l.scale,
        "offset": l.offset,
        "range": l.range,
    })
}
