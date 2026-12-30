//! Projekt MCP server (streamable HTTP transport, local only).
//!
//! The server never touches the graph: each tool sends a [`Request`] through a channel, which
//! the application handles on its own thread with [`Bridge::process`], by implementing
//! [`Host`]. Every change goes through `History` (undoable, in atomic batches: see
//! [`apply_commands`]).

mod catalog;
mod channels;
mod commands;
mod gpu_memory;
mod history;
mod panels;
mod presets;
mod server;
mod simulation;
mod tools;

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::Duration;

use projekt_graph::{Graph, NodeId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub use catalog::{CATALOG_FORMAT, catalog_json, node_types};
pub use channels::{ChannelValue, NodeChannels, channels_report, produces_channels};
pub use commands::{BatchResult, CommandError, CreatedId, McpCommand, McpNode, McpPort, apply_commands, value_json};
pub use gpu_memory::{MemoryEntry, gpu_memory_json, mb as memory_mb};
pub use panels::{McpMidi, McpTarget, McpWidget, panels_json};
pub use presets::{CueRequest, McpCue, curve_of, presets_json};
pub use history::{REDO_REFUSED, UNDO_REFUSED, redo_from_mcp, undo_from_mcp};
pub use simulation::{
    BPM_RANGE, Keys, LINK_SLOTS, LinkSlot, LinkSource, MAX_WARMUP, SLOT_CHANNELS, SimulationOptions, ValuesError, parse_values,
};
pub use server::{DEFAULT_PORT, McpServer, PORT_VAR, Wakeup, default_port, port_from, start, start_with_wakeup};

/// Largest side (in pixels) of a snapshot when the caller gives none.
pub const DEFAULT_SNAPSHOT_SIZE: u32 = 512;
/// Upper bound of the size of a snapshot.
pub const MAX_SNAPSHOT_SIZE: u32 = 2048;

/// Photo of the current graph.
#[derive(Debug, Clone)]
pub struct GraphState {
    /// File of the open project (absent: the project was never saved).
    pub path: Option<PathBuf>,
    pub graph: Graph,
    /// Component open in the editor (absent: the project root).
    pub current_component: Option<NodeId>,
    pub can_undo: bool,
    pub can_redo: bool,
}

/// Error carried by a node (invalid shader, file not found...).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeError {
    pub node: u64,
    pub kind: String,
    pub name: String,
    pub message: String,
}

/// Current errors of the graph.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ErrorReport {
    pub errors: Vec<NodeError>,
    /// Non-blocking warnings (expression in error, missing channel): the node still renders, with
    /// the entered value of the parameter.
    #[serde(default)]
    pub warnings: Vec<NodeError>,
    /// Optional precision (rendering unavailable: shader errors are not checked).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Result of an `undo` or a `redo`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryResult {
    /// False if there was nothing to undo (or to redo).
    pub done: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub revision: u64,
}

/// Request to read or change the previews (tool `set_preview_mode`). Absent: value unchanged.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PreviewRequest {
    /// Name of the preview mode (`all`, `output`, `hover`, `frozen`).
    pub mode: Option<String>,
    /// Pause the project animation (`true`) or resume it (`false`).
    pub pause: Option<bool>,
}

/// Preview settings after the request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewState {
    /// Current mode.
    pub mode: String,
    /// Names of the accepted modes.
    pub modes: Vec<String>,
    /// True if the project animation is paused.
    pub pause: bool,
}

/// Instant of a render outside the visible state (`snapshot_at`): a project time in seconds, or
/// a position of the Ableton transport in quarter notes (same conversion as `--snapshot-position`,
/// at the tempo of the render).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Instant {
    /// Project time, in seconds.
    Time(f32),
    /// Transport position, in quarter notes (the simulated transport is stopped at this position).
    Position(f64),
}

/// Request to render at a given instant (tool `snapshot_at`). Does not change the visible state.
#[derive(Debug, Clone, PartialEq)]
pub struct SnapshotRequest {
    /// Node to render; absent: the project output.
    pub node: Option<NodeId>,
    pub instant: Instant,
    /// Longest side of the image (already bounded by the tool).
    pub max_size: u32,
    /// Tempo, Projekt Link slots and warmup (already checked by the tool).
    pub options: SimulationOptions,
}

/// Transport action of an `audio.player` node (tool `transport`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransportAction {
    Play,
    Pause,
    /// Moves playback to a position, in seconds.
    Seek,
}

impl TransportAction {
    /// Name of the command on the engine side (`play`, `pause`, `seek`).
    pub fn command(self) -> &'static str {
        match self {
            Self::Play => "play",
            Self::Pause => "pause",
            Self::Seek => "seek",
        }
    }
}

/// Transport request sent to the application (tool `transport`).
#[derive(Debug, Clone, PartialEq)]
pub struct TransportRequest {
    pub node: NodeId,
    pub action: TransportAction,
    /// Position in seconds, for `Seek`.
    pub position: Option<f32>,
}

/// Change of one phrase of a `texture.subtitles` (tool `subtitles`); absent fields stay as they are.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SubtitleEdit {
    /// Index of the phrase, from 0, as listed by the tool.
    pub index: usize,
    pub start: Option<f64>,
    pub end: Option<f64>,
    pub text: Option<String>,
}

/// Request to read or retime the phrases of a `texture.subtitles` node (tool `subtitles`). Without
/// `edits` and `shift`, nothing is written.
#[derive(Debug, Clone, PartialEq)]
pub struct SubtitlesRequest {
    pub node: NodeId,
    pub edits: Vec<SubtitleEdit>,
    /// Shift of every phrase, in seconds, applied after the edits.
    pub shift: Option<f64>,
}

/// The application, seen from the server. All methods are called on the thread that calls
/// [`Bridge::process`].
pub trait Host {
    /// Current graph.
    fn graph(&mut self) -> GraphState;
    /// Applies a batch atomically (see [`apply_commands`]).
    fn apply(&mut self, commands: Vec<McpCommand>) -> Result<BatchResult, Vec<CommandError>>;
    /// Evaluates the graph if needed and reports the errors per node.
    fn errors(&mut self) -> ErrorReport;
    /// PNG image of the texture of a node, or of the output if `node` is absent, whose longest
    /// side does not exceed `max_size`.
    fn snapshot(&mut self, node: Option<NodeId>, max_size: u32) -> Result<Vec<u8>, String>;
    /// Like [`Host::snapshot`], for a host that cannot wait for the image on its thread: it may
    /// return it later. By default, the image of [`Host::snapshot`] at once.
    fn snapshot_deferred(&mut self, node: Option<NodeId>, max_size: u32) -> Reply {
        Reply::Ready(self.snapshot(node, max_size))
    }
    /// Undoes the last change. Without `force`, refused if it comes from the user
    /// (see [`undo_from_mcp`]).
    fn undo(&mut self, force: bool) -> Result<HistoryResult, String>;
    /// Redoes the last undone change, with the same rule as [`Host::undo`].
    fn redo(&mut self, force: bool) -> Result<HistoryResult, String>;
    /// Current channels of the requested nodes (all Channels nodes if `None`), as the last
    /// rendered frame produced them (see [`channels_report`]).
    fn channels(&mut self, nodes: Option<Vec<NodeId>>) -> Result<Vec<NodeChannels>, String>;
    /// Saves the open project, to `path` if given. Returns the written file. `overwrite`
    /// allows overwriting an existing file that is not the open project.
    fn save(&mut self, path: Option<PathBuf>, overwrite: bool) -> Result<PathBuf, String>;
    /// Opens a project in place of the current one. Returns the opened file.
    fn open(&mut self, path: PathBuf) -> Result<PathBuf, String>;
    /// Snapshot of the Ableton state, if available.
    fn ableton(&mut self) -> Option<Value> {
        None
    }
    /// Reads or sets the preview mode and the pause (see [`PreviewRequest`]). Unavailable by default.
    fn preview(&mut self, _request: PreviewRequest) -> Result<PreviewState, String> {
        Err("preview modes are not available in this instance".into())
    }
    /// PNG image of a node (or of the output) rendered at a given instant, without touching the
    /// visible state (see [`SnapshotRequest`]). Unavailable by default.
    fn snapshot_at(&mut self, _request: SnapshotRequest) -> Result<Vec<u8>, String> {
        Err("rendering at a given instant is not available in this instance".into())
    }
    /// Sends a transport command to an `audio.player` node (see [`TransportRequest`]).
    /// Returns a JSON summary. Unavailable by default.
    fn transport(&mut self, _request: TransportRequest) -> Result<Value, String> {
        Err("the transport is not available in this instance".into())
    }
    /// Reads or retimes the phrases of a `texture.subtitles` node by rewriting its file (see
    /// [`SubtitlesRequest`]). Returns the phrases as JSON. Unavailable by default.
    fn subtitles(&mut self, _request: SubtitlesRequest) -> Result<Value, String> {
        Err("subtitle editing is not available in this instance".into())
    }
    /// Plays a cue or recalls a preset (tool `recall_preset`), with its fade: one undoable step.
    /// Returns a JSON summary. Unavailable by default.
    fn cue(&mut self, _request: CueRequest) -> Result<Value, String> {
        Err("presets cannot be recalled in this instance".into())
    }
    /// GPU time measured per frame and per node (tool `get_performance`). Unavailable by default.
    fn performance(&mut self) -> Result<Value, String> {
        Err("performance measurement is not available in this instance".into())
    }
    /// Folder of the example projects (`list_examples`, `open_example`), if it exists.
    fn examples_folder(&self) -> Option<PathBuf> {
        None
    }
    /// Extra description of a node, added to `describe_node` as `details` (for example the
    /// capture devices and their formats for `texture.camera`). None by default.
    fn node_details(&mut self, _node: NodeId) -> Option<Value> {
        None
    }
}

/// `details` of a `describe_node` for an audio node (`audio.analysis`, `audio.player`): every
/// source selectable in the `device` parameter, as `(exact value of `device`, kind)`. Like
/// `channels.midi_in` does for the MIDI devices, it lets an agent pick a sound card input alone.
pub fn audio_sources_json(sources: &[(String, &str)]) -> Value {
    json!({
        "sources": sources.iter().map(|(device, kind)| json!({ "device": device, "kind": kind })).collect::<Vec<_>>(),
        "note": "write the `device` value of one source in the `device` parameter; an empty value is the default device of the system",
    })
}

/// Request from a tool to the application.
#[derive(Debug)]
pub enum Request {
    Graph,
    Apply(Vec<McpCommand>),
    Errors,
    Snapshot { node: Option<NodeId>, max_size: u32 },
    Undo { force: bool },
    Redo { force: bool },
    Channels { nodes: Option<Vec<NodeId>> },
    Save { path: Option<PathBuf>, overwrite: bool },
    Open { path: PathBuf },
    Ableton,
    PreviewMode(PreviewRequest),
    SnapshotAt(SnapshotRequest),
    Transport(TransportRequest),
    Subtitles(SubtitlesRequest),
    Cue(CueRequest),
    Examples,
    Performance,
    NodeDetails(NodeId),
}

/// Response from the application, in the same shape as the request.
#[derive(Debug)]
pub enum Response {
    Graph(Box<GraphState>),
    Apply(Result<BatchResult, Vec<CommandError>>),
    Errors(ErrorReport),
    Snapshot(Result<Vec<u8>, String>),
    History(Result<HistoryResult, String>),
    Channels(Result<Vec<NodeChannels>, String>),
    Path(Result<PathBuf, String>),
    Ableton(Option<Value>),
    PreviewMode(Result<PreviewState, String>),
    SnapshotAt(Result<Vec<u8>, String>),
    Transport(Result<Value, String>),
    Subtitles(Result<Value, String>),
    Cue(Result<Value, String>),
    Examples(Option<PathBuf>),
    Performance(Result<Value, String>),
    NodeDetails(Option<Value>),
}

/// Answer to a snapshot that is not ready yet: tried once per [`Bridge::process`], `None` as
/// long as it must be tried again. Never waits.
pub type Deferred = Box<dyn FnMut() -> Option<Result<Vec<u8>, String>> + Send>;

/// Result of [`Host::snapshot_deferred`].
pub enum Reply {
    Ready(Result<Vec<u8>, String>),
    Later(Deferred),
}

/// A request whose answer is awaited by the host.
type Waiting = (tokio::sync::oneshot::Sender<Response>, Deferred);

pub(crate) struct Message {
    pub request: Request,
    pub response: tokio::sync::oneshot::Sender<Response>,
}

/// Application side of the channel: to be polled regularly (once per frame, for example).
pub struct Bridge {
    rx: mpsc::Receiver<Message>,
    waiting: Mutex<Vec<Waiting>>,
}

impl Bridge {
    /// Handles the pending requests without blocking; returns their count. Deferred answers
    /// that are ready are sent first.
    pub fn process(&self, host: &mut dyn Host) -> usize {
        self.send_ready();
        let mut n = 0;
        while let Ok(m) = self.rx.try_recv() {
            self.respond(host, m);
            n += 1;
        }
        n
    }

    /// True while a deferred answer is awaited: [`Bridge::process`] must be called again soon.
    pub fn waiting(&self) -> bool {
        !self.waiting.lock().unwrap_or_else(PoisonError::into_inner).is_empty()
    }

    fn send_ready(&self) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        for (response, mut answer) in std::mem::take(&mut *waiting) {
            // The tool gave up (timeout): the answer is dropped.
            if response.is_closed() {
                continue;
            }
            match answer() {
                Some(image) => {
                    let _ = response.send(Response::Snapshot(image));
                }
                None => waiting.push((response, answer)),
            }
        }
    }

    fn respond(&self, host: &mut dyn Host, m: Message) {
        match m.request {
            Request::Snapshot { node, max_size } => match host.snapshot_deferred(node, max_size) {
                Reply::Ready(image) => {
                    let _ = m.response.send(Response::Snapshot(image));
                }
                Reply::Later(answer) => {
                    self.waiting.lock().unwrap_or_else(PoisonError::into_inner).push((m.response, answer));
                }
            },
            request => respond(host, Message { request, response: m.response }),
        }
    }

    /// Waits for a request (at most `timeout`) and handles it: for a dedicated thread (tests).
    /// Returns false if the channel is closed or if the timeout elapsed.
    pub fn process_one(&self, host: &mut dyn Host, timeout: Duration) -> bool {
        self.send_ready();
        match self.rx.recv_timeout(timeout) {
            Ok(m) => {
                self.respond(host, m);
                true
            }
            Err(_) => false,
        }
    }
}

fn respond(host: &mut dyn Host, m: Message) {
    let r = match m.request {
        Request::Graph => Response::Graph(Box::new(host.graph())),
        Request::Apply(c) => Response::Apply(host.apply(c)),
        Request::Errors => Response::Errors(host.errors()),
        Request::Snapshot { node, max_size } => Response::Snapshot(host.snapshot(node, max_size)),
        Request::Undo { force } => Response::History(host.undo(force)),
        Request::Redo { force } => Response::History(host.redo(force)),
        Request::Channels { nodes } => Response::Channels(host.channels(nodes)),
        Request::Save { path, overwrite } => Response::Path(host.save(path, overwrite)),
        Request::Open { path } => Response::Path(host.open(path)),
        Request::Ableton => Response::Ableton(host.ableton()),
        Request::PreviewMode(d) => Response::PreviewMode(host.preview(d)),
        Request::SnapshotAt(d) => Response::SnapshotAt(host.snapshot_at(d)),
        Request::Transport(d) => Response::Transport(host.transport(d)),
        Request::Subtitles(d) => Response::Subtitles(host.subtitles(d)),
        Request::Cue(d) => Response::Cue(host.cue(d)),
        Request::Examples => Response::Examples(host.examples_folder()),
        Request::Performance => Response::Performance(host.performance()),
        Request::NodeDetails(node) => Response::NodeDetails(host.node_details(node)),
    };
    let _ = m.response.send(r);
}

pub(crate) fn channel() -> (mpsc::Sender<Message>, Bridge) {
    let (tx, rx) = mpsc::channel();
    (tx, Bridge { rx, waiting: Mutex::default() })
}

/// Encodes an image as PNG, shrunk if its longest side exceeds `max_size`.
pub fn bounded_png(img: &image::RgbaImage, max_size: u32) -> Result<Vec<u8>, String> {
    let max_size = max_size.clamp(1, MAX_SNAPSHOT_SIZE);
    let (w, h) = img.dimensions();
    let longest = w.max(h);
    let mut output = std::io::Cursor::new(Vec::new());
    let write = |i: &image::RgbaImage, s: &mut std::io::Cursor<Vec<u8>>| {
        i.write_to(s, image::ImageFormat::Png).map_err(|e| format!("PNG encoding failed: {e}"))
    };
    if longest > max_size {
        let (nw, nh) = ((w * max_size / longest).max(1), (h * max_size / longest).max(1));
        let shrunk = image::imageops::resize(img, nw, nh, image::imageops::FilterType::Triangle);
        write(&shrunk, &mut output)?;
    } else {
        write(img, &mut output)?;
    }
    Ok(output.into_inner())
}
