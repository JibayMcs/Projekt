//! Built-in MCP server: startup, and the host that acts on the project for the tools.
//!
//! [`McpHost`] does not depend on the interface: the application builds it every frame with
//! its project and its engine, then handles the pending requests (see `app.rs`). Every
//! change goes through `History`, so it shows up in the editor on the next frame. It is
//! marked as coming from the MCP: an agent can only undo a change of the same origin
//! (see [`projekt_mcp::undo_from_mcp`]).

use std::path::{Path, PathBuf};
use std::time::Instant;

use projekt_engine::cues::CueAction;
use projekt_engine::{Engine, RollingTimes};
use projekt_i18n::t;
use projekt_graph::{NodeId, Origin};
use projekt_link::{LinkSnapshot, SLOTS};
use projekt_mcp::{
    BatchResult, Bridge, CommandError, CueRequest, ErrorReport, GraphState, HistoryResult, Host, McpCommand, McpServer, NodeChannels, NodeError,
    PreviewRequest, PreviewState, Reply, SnapshotRequest, SubtitlesRequest, TransportRequest, apply_commands, bounded_png, channels_report, redo_from_mcp,
    start_with_wakeup, undo_from_mcp,
};
use serde_json::{Value, json};

use crate::code_window::CodeWindows;
use crate::comments::CommentsState;
use crate::preview_modes::{PreviewMode, PreviewSettings};
use crate::project::{Project, save_document};
use crate::sync::commit_name;

/// Environment variable: `0`, `false`, `off` or `no` disable the MCP server.
pub const VARIABLE_ACTIVATION: &str = "PROJEKT_MCP";

/// Decides whether the MCP server starts at launch: no if `--no-mcp` is given or if the
/// [`VARIABLE_ACTIVATION`] variable disables it.
pub fn request_active(without_mcp: bool, env_value: Option<&str>) -> bool {
    if without_mcp {
        return false;
    }
    !matches!(env_value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("0" | "false" | "off" | "no"))
}

/// Extension of the project files the MCP reads or writes (no dot, case-insensitive).
pub const EXTENSION_PROJECT: &str = "projekt";

/// Refuses a path that is not a `.projekt` file: the MCP neither reads nor writes any other file type.
pub fn verify_file_project(path: &Path) -> Result<(), String> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION_PROJECT)) {
        Ok(())
    } else {
        Err(format!("path refused: {} is not a .projekt file", path.display()))
    }
}

/// Checks the target of a `save_project` given a path: `.projekt` file, existing parent folder,
/// and no overwriting of another file without `overwrite`. `open`: the files of the open
/// project (the current project, and the main project during a scene), which may be rewritten.
pub fn verify_target_saving(target: &Path, open: &[&Path], overwrite: bool) -> Result<(), String> {
    verify_file_project(target)?;
    let folder = match target.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    if !folder.is_dir() {
        return Err(format!("save refused: the folder {} does not exist", folder.display()));
    }
    if target.exists() && !overwrite && !open.iter().any(|o| same_file(target, o)) {
        return Err(format!(
            "save refused: {} already exists and is not the open project (overwrite=true to overwrite it)",
            target.display()
        ));
    }
    Ok(())
}

/// True if both paths designate the same file (canonical paths when they exist).
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// Running server and its bridge, to be handled once per frame.
pub struct Mcp {
    pub server: McpServer,
    pub bridge: Bridge,
}

/// Start of the message for an MCP port already held by another Projekt instance.
pub fn prefix_other_instance() -> String {
    t!("mcp.prefix_other_instance")
}

/// Starts the server on `127.0.0.1:port`, with no particular wakeup (see [`launch_with_wakeup`]).
pub fn launch(port: u16) -> Result<Mcp, String> {
    launch_with_wakeup(port, std::sync::Arc::new(|| {}))
}

/// Starts the server on `127.0.0.1:port`. `wakeup` is called on every request to wake the
/// interface, even minimized or hidden. A busy port gives a message, not a fatal error:
/// usually another Projekt instance already holds the port, which the message says, on
/// standard output as in the window (status bar).
pub fn launch_with_wakeup(port: u16, wakeup: projekt_mcp::Wakeup) -> Result<Mcp, String> {
    match start_with_wakeup(port, wakeup) {
        Ok((server, bridge)) => Ok(Mcp { server, bridge }),
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            let text = t!("mcp.port_busy", prefix = prefix_other_instance(), port = port);
            println!("{text}");
            Err(text)
        }
        Err(e) => Err(t!("mcp.start_error", port = port, error = e)),
    }
}

/// Server host: the open project (and the main project when a scene is loaded), the render
/// engine if there is one, the displayed component and the evaluation instant. Without an engine
/// (no GPU), the render tools answer with a clear error, while edits, undo and saving
/// remain available.
pub struct McpHost<'a> {
    pub project: &'a mut Project,
    /// Main project set aside during a scene (see `project::put_scene`).
    pub main: &'a mut Option<Project>,
    pub engine: Option<&'a mut Engine>,
    /// Component open in the editor (`None`: root).
    pub component: Option<NodeId>,
    /// Time of the current frame (seconds): reads evaluate at this instant, so they do not
    /// advance temporal nodes (feedback) beyond the frame.
    pub time: f32,
    /// Set to true by `open`: the application must reset the displayed document.
    pub project_replaces: bool,
    /// Preview settings (mode, pause), absent outside the application (tests): the
    /// `set_preview_mode` tool then answers with an error.
    pub settings: Option<&'a mut PreviewSettings>,
    /// Code windows of the application: their pending typing is committed before an agent
    /// removes nodes, walks the history, saves or opens a project.
    pub code_windows: Option<&'a mut CodeWindows>,
    /// Node name being typed, and note or frame window of the application: committed before an
    /// agent saves or opens a project.
    pub renaming: Option<&'a mut Option<(NodeId, String)>>,
    pub comments: Option<&'a mut CommentsState>,
    /// CPU times of the whole frames of the application (interface included), absent outside
    /// the application: `get_performance` then reports them as null.
    pub frame_times: Option<&'a RollingTimes>,
    /// Cue player of the application, absent outside it: `recall_preset` then answers with an
    /// error.
    pub cues: Option<&'a mut crate::cues_panel::CuePanel>,
}

impl McpHost<'_> {
    /// Commits all the pending typing of the code windows, docked or detached: once its node or
    /// its document is gone, it would be lost, and a save would write the previous code.
    fn commit_code(&mut self) {
        if let Some(w) = self.code_windows.as_deref_mut() {
            // Setting the code of an existing node is not refused: nothing to report.
            w.flush(&mut self.project.history, Instant::now(), true);
        }
    }

    /// Commits all the typing in progress, as `App::commit_typing` does.
    fn commit_typing(&mut self) -> Result<(), String> {
        self.commit_code();
        if let Some(renaming) = self.renaming.as_deref_mut() {
            commit_name(&mut self.project.history, renaming)?;
        }
        if let Some(comments) = self.comments.as_deref_mut() {
            comments.commit(&mut self.project.history)?;
        }
        Ok(())
    }

    fn state_history(&self, done: bool) -> HistoryResult {
        HistoryResult {
            done,
            can_undo: self.project.history.can_undo(),
            can_redo: self.project.history.can_redo(),
            revision: self.project.history.graph().revision(),
        }
    }
}

/// First `output.screen` node of the graph: the output rendered by default.
fn output_by_default(graph: &projekt_graph::Graph) -> Option<NodeId> {
    graph.nodes().find(|n| n.kind == "output.screen").map(|n| n.id)
}

impl McpHost<'_> {
    /// Brings the node a snapshot looks at up to date and returns it.
    fn evaluate_for_snapshot(&mut self, node: Option<NodeId>) -> Result<NodeId, String> {
        let Some(engine) = self.engine.as_deref_mut() else { return Err(WITHOUT_GPU.into()) };
        let graph = self.project.history.graph();
        let target = match node {
            Some(n) if graph.node(n).is_some() => n,
            Some(n) => return Err(format!("node {} not found", n.0)),
            None => output_by_default(graph)
                .ok_or("the project has no output.screen node: give the node to look at (node)")?,
        };
        engine.evaluate(graph, self.time, &[target]).map_err(|e| e.to_string())?;
        if let Some(e) = engine.error(target) {
            return Err(format!("node in error: {e}"));
        }
        Ok(target)
    }
}

impl Host for McpHost<'_> {
    fn graph(&mut self) -> GraphState {
        GraphState {
            path: self.project.path.clone(),
            graph: self.project.history.graph().clone(),
            current_component: self.component,
            can_undo: self.project.history.can_undo(),
            can_redo: self.project.history.can_redo(),
        }
    }

    fn apply(&mut self, commands: Vec<McpCommand>) -> Result<BatchResult, Vec<CommandError>> {
        if commands.iter().any(|c| matches!(c, McpCommand::RemoveNode { .. })) {
            self.commit_code();
        }
        self.project.history.with_origin(Origin::Mcp, |h| apply_commands(h, commands))
    }

    fn errors(&mut self) -> ErrorReport {
        let frozen = self.settings.as_deref().is_some_and(|s| s.mode == PreviewMode::Frozen);
        let Some(engine) = self.engine.as_deref_mut() else {
            return ErrorReport { errors: vec![], warnings: vec![], note: Some(WITHOUT_GPU.into()) };
        };
        // Evaluate the nodes so the errors are up to date. When previews are frozen, only those
        // not walked since the graph changed: the others keep their state.
        let graph = self.project.history.graph();
        let ids: Vec<NodeId> =
            graph.nodes().map(|n| n.id).filter(|n| !frozen || !(graph.is_structural(*n) || engine.up_to_date(graph, *n))).collect();
        if !ids.is_empty()
            && let Err(e) = engine.evaluate(graph, self.time, &ids)
        {
            return ErrorReport { errors: vec![], warnings: vec![], note: Some(e.to_string()) };
        }
        let report = |message: fn(&Engine, NodeId) -> Option<&str>| {
            graph
                .nodes()
                .filter_map(|n| {
                    message(engine, n.id).map(|m| NodeError {
                        node: n.id.0,
                        kind: n.kind.clone(),
                        name: n.name.clone(),
                        message: m.to_string(),
                    })
                })
                .collect()
        };
        ErrorReport { errors: report(Engine::error), warnings: report(Engine::warning), note: None }
    }

    /// Preview of a node, evaluated at the last frame's time. The time is the frame's, and
    /// evaluation only redoes nodes whose inputs changed: a downstream node that leads to no
    /// output, or a feedback node already evaluated in the frame, thus does not advance by an
    /// extra step.
    fn preview(&mut self, request: PreviewRequest) -> Result<PreviewState, String> {
        let Some(settings) = self.settings.as_deref_mut() else {
            return Err("preview modes are not available in this instance".into());
        };
        if let Some(name) = request.mode {
            settings.mode = PreviewMode::from_name(&name)
                .ok_or_else(|| format!("unknown preview mode \"{name}\" (values: {})", PreviewMode::names()))?;
        }
        if let Some(pause) = request.pause {
            settings.clock.set_paused(pause, std::time::Instant::now());
        }
        Ok(PreviewState {
            mode: settings.mode.name().into(),
            modes: PreviewMode::ALL.iter().map(|m| m.name().into()).collect(),
            pause: settings.clock.paused(),
        })
    }

    fn snapshot(&mut self, node: Option<NodeId>, max_size: u32) -> Result<Vec<u8>, String> {
        let target = self.evaluate_for_snapshot(node)?;
        let Some(engine) = self.engine.as_deref() else { return Err(WITHOUT_GPU.into()) };
        let image = engine.read_rgba8(target).map_err(|e| e.to_string())?;
        bounded_png(&image, max_size)
    }

    /// The interface never waits for the GPU: the image is collected a frame or more later.
    fn snapshot_deferred(&mut self, node: Option<NodeId>, max_size: u32) -> Reply {
        let request = self.evaluate_for_snapshot(node).and_then(|target| {
            let engine = self.engine.as_deref().ok_or(WITHOUT_GPU)?;
            engine.request_rgba8(target).map_err(|e| e.to_string())
        });
        match request {
            Err(e) => Reply::Ready(Err(e)),
            Ok(mut request) => Reply::Later(Box::new(move || {
                Some(request.try_take()?.map_err(|e| e.to_string()).and_then(|image| bounded_png(&image, max_size)))
            })),
        }
    }


    fn undo(&mut self, force: bool) -> Result<HistoryResult, String> {
        self.commit_code();
        let done = undo_from_mcp(&mut self.project.history, force)?;
        Ok(self.state_history(done))
    }

    fn redo(&mut self, force: bool) -> Result<HistoryResult, String> {
        self.commit_code();
        let done = redo_from_mcp(&mut self.project.history, force)?;
        Ok(self.state_history(done))
    }

    /// Values read from the engine, as the last frame produced them (no evaluation:
    /// temporal nodes do not move).
    fn channels(&mut self, nodes: Option<Vec<NodeId>>) -> Result<Vec<NodeChannels>, String> {
        let Some(engine) = self.engine.as_deref() else { return Err(WITHOUT_GPU.into()) };
        channels_report(self.project.history.graph(), nodes.as_deref(), |n| engine.channels(n).to_vec())
    }

    /// A given path must be a `.projekt` in an existing folder, and does not replace another
    /// file without `overwrite` (see [`verify_target_saving`]).
    fn save(&mut self, path: Option<PathBuf>, overwrite: bool) -> Result<PathBuf, String> {
        if let Some(target) = &path {
            let open: Vec<&Path> = [self.project.path.as_deref(), self.main.as_ref().and_then(|p| p.path.as_deref())]
                .into_iter()
                .flatten()
                .collect();
            verify_target_saving(target, &open, overwrite)?;
        }
        self.commit_typing()?;
        let saved = save_document(&mut *self.project, &mut *self.main, path.as_deref())?;
        // "Save as" in another folder: the relative paths are read from it at once.
        if let Some(engine) = self.engine.as_deref_mut() {
            engine.set_project_folder(self.project.path.as_deref().and_then(Path::parent));
        }
        Ok(saved)
    }

    /// Refused if the file is not a `.projekt`, or if the current project has unsaved
    /// changes: opening must never erase work that exists only in the session copy.
    fn open(&mut self, path: PathBuf) -> Result<PathBuf, String> {
        verify_file_project(&path)?;
        // Before the decision: what was typed a moment ago is an unsaved change like any other.
        self.commit_typing()?;
        if self.project.modified() || self.main.as_ref().is_some_and(Project::modified) {
            return Err(
                "open refused: the current project has unsaved changes (save first with save_project)"
                    .into(),
            );
        }
        let project = Project::open(&path)?;
        *self.main = None;
        *self.project = project;
        // The engine is replaced here, not after the batch: the requests that follow, and the
        // tools used while the window is hidden (no UI frame), read the new project's folder.
        if let Some(engine) = self.engine.as_deref_mut() {
            *engine = engine.fresh_for_project(self.project.path.as_deref().and_then(Path::parent));
        }
        self.project_replaces = true;
        Ok(path)
    }

    fn ableton(&mut self) -> Option<Value> {
        self.engine.as_deref().and_then(Engine::ableton).map(state_ableton)
    }

    /// Separate render (fresh engine, see `cli::render_framing`): the visible state does not move.
    fn snapshot_at(&mut self, request: SnapshotRequest) -> Result<Vec<u8>, String> {
        let graph = self.project.history.graph();
        if let Some(n) = request.node
            && graph.node(n).is_none()
        {
            return Err(format!("node {} not found", n.0));
        }
        let folder = self.project.path.as_deref().and_then(Path::parent);
        // Tempo received from Live, if any: used when neither the request nor the scene has one.
        let live_bpm = self
            .engine
            .as_deref()
            .and_then(Engine::ableton)
            .and_then(|s| s.transport().received_at.map(|_| f64::from(s.transport().bpm)))
            .filter(|b| *b > 0.0);
        let image = crate::cli::render_framing(graph, request.node, request.instant, folder, &request.options, live_bpm)?;
        bounded_png(&image, request.max_size)
    }

    /// Plays a cue or recalls a preset through the player of the application: one undoable step
    /// marked as coming from the MCP.
    fn cue(&mut self, request: CueRequest) -> Result<Value, String> {
        let Some(panel) = self.cues.as_deref_mut() else { return Err("presets cannot be recalled in this instance".into()) };
        let action = match request {
            CueRequest::Next => CueAction::Next,
            CueRequest::Previous => CueAction::Previous,
            CueRequest::Go(i) => CueAction::Go(i),
            CueRequest::Recall { preset, fade, curve } => CueAction::Recall { preset, fade, curve },
        };
        let played = self.project.history.with_origin(Origin::Mcp, |h| panel.trigger(h, action))?;
        let status = panel.player.status(self.project.history.graph());
        Ok(json!({
            "played": played,
            "current_cue": status.current,
            "cue_count": status.count,
            "fading": panel.fading(),
            "revision": self.project.history.graph().revision(),
        }))
    }

    /// Transport command of an `audio.player` node, through the visible engine (evaluated node).
    fn transport(&mut self, request: TransportRequest) -> Result<Value, String> {
        let Some(engine) = self.engine.as_deref_mut() else { return Err(WITHOUT_GPU.into()) };
        let command = request.action.command();
        engine.command(request.node, command, request.position.unwrap_or(0.0))?;
        Ok(json!({ "node": request.node.0, "action": command, "position": request.position }))
    }

    /// Rewrites the file of a `texture.subtitles` (the node reloads it by itself, its file print changed).
    fn subtitles(&mut self, request: SubtitlesRequest) -> Result<Value, String> {
        let edits: Vec<projekt_engine::subtitles::CueEdit> = request
            .edits
            .into_iter()
            .map(|e| projekt_engine::subtitles::CueEdit { index: e.index, start: e.start, end: e.end, text: e.text })
            .collect();
        let folder = self.project.path.as_deref().and_then(Path::parent);
        projekt_engine::subtitles::edit_node_json(self.project.history.graph(), request.node, folder, &edits, request.shift)
    }

    fn performance(&mut self) -> Result<Value, String> {
        let Some(engine) = self.engine.as_deref() else { return Err(WITHOUT_GPU.into()) };
        Ok(crate::performance::report(self.project.history.graph(), engine, self.frame_times))
    }

    fn examples_folder(&self) -> Option<PathBuf> {
        folder_examples_by_default()
    }

    fn node_details(&mut self, node: NodeId) -> Option<Value> {
        let kind = self.project.history.graph().node(node)?.kind.clone();
        match kind.as_str() {
            "audio.analysis" => {
                // Non-blocking: this runs on the interface thread. The cached list is enough, and
                // the enumeration refreshes in the background.
                let devices = projekt_audio::devices();
                return Some(audio_analysis_details(&devices, self.engine.as_deref().and_then(Engine::ableton)));
            }
            "audio.player" => return Some(audio_player_details(&projekt_audio::outputs())),
            "texture.subtitles" => {
                let engine = self.engine.as_deref()?;
                return Some(subtitles_details(engine.channels(node), engine.info(node)));
            }
            // The info lists the mesh, node and material names that the filters accept.
            "geometry.import_gltf" => return Some(json!({ "info": self.engine.as_deref()?.info(node) })),
            "texture.screen_capture" => {
                let info = self.engine.as_deref().and_then(|e| e.info(node)).map(str::to_string);
                return Some(screen_capture_details(&projekt_video::screen::source_list(), info));
            }
            "texture.image_layers" => {
                let graph = self.project.history.graph();
                let file = match graph.node(node)?.params.get("file") {
                    Some(projekt_graph::ParamValue::Text(t)) if !t.trim().is_empty() => t.clone(),
                    _ => return Some(json!({ "layers": [] })),
                };
                let folder = self.project.path.as_deref().and_then(Path::parent);
                let layers = projekt_engine::psd::cached_layers(&projekt_engine::files::resolve_path(&file, folder));
                let info = self.engine.as_deref().and_then(|e| e.info(node)).map(str::to_string);
                return Some(image_layers_details(layers.as_deref().map(Vec::as_slice), info));
            }
            "texture.camera" => {}
            _ => return None,
        }
        let info = self.engine.as_deref().and_then(|e| e.info(node)).map(str::to_string);
        Some(json!({ "devices": camera_devices_json(&projekt_video::camera::device_list()), "info": info }))
    }
}

/// `details` of an `audio.analysis`: the sources of [`projekt_audio::devices`] (system output,
/// `output: <name>`, inputs) with their exact value for the `device` parameter, and the Ableton
/// source (`source` = 2): the Projekt Link slots seen, and whether each one sends its analysis.
pub fn audio_analysis_details(devices: &[String], ableton: Option<&LinkSnapshot>) -> Value {
    let sources: Vec<(String, &str)> = devices
        .iter()
        .map(|d| {
            let kind = match projekt_audio::kind_of(d) {
                projekt_audio::DeviceKind::SystemOutput => "system output (loopback of the default output)",
                projekt_audio::DeviceKind::LoopbackOutput => "output captured in loopback",
                projekt_audio::DeviceKind::Input => "input (microphone, line, sound card input)",
            };
            (d.clone(), kind)
        })
        .collect();
    let mut details = projekt_mcp::audio_sources_json(&sources);
    let slots: Vec<Value> = ableton
        .map(|s| {
            s.seen_slots()
                .into_iter()
                .map(|n| {
                    let kind = s.slot(n).map(|x| x.kind.clone()).unwrap_or_default();
                    json!({ "slot": n, "kind": kind, "sends_analysis": s.analysis(n).is_some() })
                })
                .collect()
        })
        .unwrap_or_default();
    details["ableton"] = json!({
        "source": 2,
        "slots": slots,
        "note": "Ableton source: set `source` to 2 and `slot` to the slot of a Projekt Link FX plugin \
                 that sends its analysis (`sends_analysis`); `device` is then ignored. This is the \
                 source to use when Ableton plays through an ASIO driver, which the loopback capture \
                 of an output never hears. 0 = device, 1 = file.",
    });
    details
}

/// `details` of a `texture.subtitles`: the number of phrases loaded, the index of the current
/// phrase (-1 when none) and its text, from the `events` channels and the node info.
pub fn subtitles_details(channels: &[(String, f32)], current: Option<&str>) -> Value {
    let get = |name: &str| channels.iter().find(|(k, _)| k == name).map(|(_, v)| *v);
    json!({
        "count": get("count").map_or(0, |v| v as i64),
        "line": get("line").map_or(-1, |v| v as i64),
        "current": current,
        "time": get("time"),
    })
}

/// `details` of an `audio.player`: the empty value (default output), then each output by its name.
pub fn audio_player_details(outputs: &[String]) -> Value {
    let mut sources = vec![(String::new(), "default output of the system")];
    sources.extend(outputs.iter().map(|o| (o.clone(), "output")));
    projekt_mcp::audio_sources_json(&sources)
}

/// Capture devices as described to the agents (`describe_node` of a `texture.camera`).
pub fn camera_devices_json(devices: &[projekt_video::camera::DeviceInfo]) -> Value {
    Value::Array(
        devices
            .iter()
            .map(|d| json!({ "name": d.name, "id": d.id, "modes": d.modes().iter().map(|m| m.text()).collect::<Vec<_>>() }))
            .collect(),
    )
}

/// `details` of a `texture.image_layers`: every layer and group (top to bottom) with the exact
/// value to write in `layer`. `None` until the node has read its file.
pub fn image_layers_details(layers: Option<&[projekt_engine::psd::LayerEntry]>, info: Option<String>) -> Value {
    let list: Vec<Value> = layers
        .unwrap_or_default()
        .iter()
        .map(|l| json!({ "layer": l.path, "group": l.group, "visible": l.visible }))
        .collect();
    json!({
        "layers": list,
        "read": layers.is_some(),
        "info": info,
        "note": "Write a `layer` value as is in the `layer` parameter (a name alone also works); \
                 empty: the merged image. `read` false: the file is not read yet, describe the node again.",
    })
}

/// `details` of a `texture.screen_capture`: every screen and window with the exact value to
/// write in `source`, the current state (`info`) and the limits of the platform.
pub fn screen_capture_details(sources: &[projekt_video::screen::SourceInfo], info: Option<String>) -> Value {
    let list: Vec<Value> = sources
        .iter()
        .map(|s| {
            json!({
                "source": s.value(),
                "kind": s.kind.prefix(),
                "name": s.name,
                "id": s.id,
                "x": s.x,
                "y": s.y,
                "width": s.width,
                "height": s.height,
                "primary": s.primary,
            })
        })
        .collect();
    json!({
        "sources": list,
        "info": info,
        "error": projekt_video::screen::source_list_error(),
        "platform_note": projekt_video::screen::platform_note(),
        "note": "Write the `source` value as is (`screen: <name>` or `window: <title>`), or a part of a \
                 window title (`window: firefox`), or `screen: 2` (screens counted from 1); empty: the \
                 primary screen. On Linux, `portal` (or `portal: <label>`) opens a system dialog where the \
                 user chooses what to share (desktop portal and PipeWire); in a Wayland session, screens \
                 and an empty source go through it too, and `window:` only finds XWayland windows. \
                 The region (`region_*`) is in pixels of the source, 0 width or height = to the edge.",
    })
}

/// Variable giving the folder of the example projects (otherwise, the repository's `examples`
/// folder, when the application runs from a repository).
pub const VARIABLE_EXAMPLES: &str = "PROJEKT_EXAMPLES";

/// Examples folder: `PROJEKT_EXAMPLES`, or `examples` at the repository root (development
/// repository). `None` if neither exists.
pub fn folder_examples_by_default() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os(VARIABLE_EXAMPLES).map(PathBuf::from) {
        return d.is_dir().then_some(d);
    }
    let drop = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    drop.is_dir().then(|| drop.canonicalize().unwrap_or(drop))
}

const WITHOUT_GPU: &str = "rendering unavailable: no GPU adapter";

/// Ableton snapshot (Projekt Link) readable by an agent: tempo, position, present slots.
pub fn state_ableton(s: &LinkSnapshot) -> Value {
    let t = s.transport();
    let slots: Vec<Value> = (1..=SLOTS as u8)
        .filter(|&i| s.present(i) || s.analysis(i).is_some())
        .map(|i| {
            json!({
                "slot": i,
                "macros": (1..=projekt_link::MACROS as u8).map(|m| s.macro_value(i, m)).collect::<Vec<f32>>(),
                "level_rms": s.level_rms(i),
                "level_peak": s.level_peak(i),
                "kind": s.slot(i).map(|x| x.kind.clone()).unwrap_or_default(),
                "analysis": s.analysis(i).map(|v| {
                    projekt_audio::CHANNEL_NAMES.iter().zip(v).map(|(k, x)| (k.to_string(), json!(x))).collect::<serde_json::Map<_, _>>()
                }),
            })
        })
        .collect();
    json!({
        "tempo": t.bpm,
        "playing": t.playing,
        "position": s.position(),
        "signature": [t.num, t.den],
        "slots": slots,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Command, Graph, History, ParamValue};
    use projekt_mcp::{McpNode, McpPort};

    fn project_empty() -> (Project, Option<Project>) {
        (Project::from_graph(Graph::new(), None), None)
    }

    fn host<'a>(p: &'a mut Project, main: &'a mut Option<Project>) -> McpHost<'a> {
        McpHost { project: p, main, engine: None, component: None, time: 0.0, project_replaces: false, settings: None, code_windows: None, renaming: None, comments: None, frame_times: None, cues: None }
    }

    #[test]
    fn audio_nodes_list_their_sources_with_the_exact_device_value() {
        let simulated = ["system output", "output: OUT 1-2 (BEHRINGER UMC 404HD 192k)", "IN 1-2 (BEHRINGER UMC 404HD 192k)"].map(String::from);
        let d = audio_analysis_details(&simulated, None);
        let sources = d["sources"].as_array().unwrap();
        assert_eq!(sources.len(), 3);
        assert_eq!(sources[0]["device"], "system output");
        assert_eq!(sources[1]["device"], "output: OUT 1-2 (BEHRINGER UMC 404HD 192k)");
        assert!(sources[1]["kind"].as_str().unwrap().contains("loopback"));
        assert!(sources[2]["kind"].as_str().unwrap().starts_with("input"));
        assert_eq!(d["ableton"]["source"], 2);
        assert_eq!(d["ableton"]["slots"].as_array().map(Vec::len), Some(0));
        let p = audio_player_details(&["Speakers".to_string()]);
        assert_eq!(p["sources"][0]["device"], "");
        assert_eq!(p["sources"][1]["device"], "Speakers");
    }

    #[test]
    fn ableton_state_lists_slots_1_to_16_with_their_analysis() {
        use projekt_link_core::{Event, osc::Incoming};
        let t0 = std::time::Instant::now();
        let mut state = projekt_link::LinkState::default();
        state.apply(&Incoming::Hello { slot: 16, kind: "master".into(), version: "0.1.0".into() }, t0);
        state.apply(&Incoming::Event(Event::Macro { slot: 16, index: 8, value: 0.5 }), t0);
        state.apply(&Incoming::Event(Event::Analysis { slot: 2, values: [0.25, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0] }), t0);
        let snapshot = LinkSnapshot { state, at: t0 };
        let v = state_ableton(&snapshot);
        let slots = v["slots"].as_array().unwrap();
        assert_eq!(slots.iter().map(|s| s["slot"].as_u64().unwrap()).collect::<Vec<_>>(), vec![2, 16]);
        assert_eq!(slots[0]["analysis"]["bass"], 0.25);
        assert_eq!(slots[0]["analysis"]["level"], 0.5);
        assert!(slots[1]["analysis"].is_null());
        assert_eq!(slots[1]["macros"][7], 0.5);
        let d = audio_analysis_details(&[], Some(&snapshot));
        assert_eq!(d["ableton"]["slots"][0]["slot"], 2);
        assert_eq!(d["ableton"]["slots"][0]["sends_analysis"], true);
        assert_eq!(d["ableton"]["slots"][1]["sends_analysis"], false);
    }

    #[test]
    fn request_follows_the_option_and_the_variable() {
        assert!(request_active(false, None));
        assert!(request_active(false, Some("1")));
        assert!(!request_active(true, None));
        assert!(!request_active(false, Some("0")));
        assert!(!request_active(false, Some(" OFF ")));
        assert!(!request_active(false, Some("false")));
    }

    #[test]
    fn batch_add_is_undone_by_one_undo() {
        let (mut p, mut main) = project_empty();
        let mut h = host(&mut p, &mut main);
        let commands = vec![
            McpCommand::AddNode {
                kind: "texture.color".into(),
                position: [0.0, 0.0],
                name: None,
                ref_: Some("c".into()),
                params: Default::default(),
            },
            McpCommand::AddNode {
                kind: "output.screen".into(),
                position: [240.0, 0.0],
                name: None,
                ref_: Some("s".into()),
                params: Default::default(),
            },
            McpCommand::Connect {
                from: McpPort { node: McpNode::Ref("c".into()), port: "output".into() },
                to: McpPort { node: McpNode::Ref("s".into()), port: "input".into() },
            },
        ];
        let r = h.apply(commands).expect("valid batch");
        assert_eq!(r.created_ids.len(), 2);
        assert_eq!(h.graph().graph.nodes().count(), 2);
        let cancelled = h.undo(false).unwrap();
        assert!(cancelled.done && cancelled.can_redo && !cancelled.can_undo);
        assert_eq!(h.graph().graph.nodes().count(), 0, "a single undo reverts the whole batch");
        assert!(!h.undo(false).unwrap().done, "nothing to undo");
        assert!(h.redo(false).unwrap().done);
        assert_eq!(h.graph().graph.nodes().count(), 2);
    }

    #[test]
    fn removing_a_node_commits_its_pending_typing_first() {
        let (mut p, mut main) = project_empty();
        let n = p.history.apply(Command::AddNode { kind: "texture.shader".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        let mut windows = CodeWindows::default();
        windows.open(&egui::Context::default(), &p.history, n);
        windows.type_pending(&mut p.history, n, "// typed");
        let mut h = host(&mut p, &mut main);
        h.code_windows = Some(&mut windows);
        h.apply(vec![McpCommand::RemoveNode { node: McpNode::Id(n.0) }]).unwrap();
        p.history.undo().unwrap();
        assert_eq!(p.history.graph().node(n).and_then(|x| x.params.get("code")), Some(&ParamValue::Text("// typed".into())));
    }

    /// A project saved in `file` holding one shader, whose code window has `typed` not sent yet.
    fn project_with_pending_code(file: &Path, typed: &str) -> (Project, NodeId, CodeWindows) {
        let mut p = Project::empty();
        let n = p.history.apply(Command::AddNode { kind: "texture.shader".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        p.save_under(file).unwrap();
        let mut windows = CodeWindows::default();
        windows.open(&egui::Context::default(), &p.history, n);
        windows.type_pending(&mut p.history, n, typed);
        (p, n, windows)
    }

    #[test]
    fn save_project_right_after_a_keystroke_writes_the_last_code() {
        let d = mcp_folder("save-pending-code");
        let file = d.join("a.projekt");
        let (mut p, n, mut windows) = project_with_pending_code(&file, "// last text");
        let mut main = None;
        let mut h = host(&mut p, &mut main);
        h.code_windows = Some(&mut windows);
        h.save(None, false).unwrap();
        let written = Project::open(&file).unwrap();
        assert_eq!(written.history.graph().node(n).and_then(|x| x.params.get("code")), Some(&ParamValue::Text("// last text".into())));
        assert!(!p.modified(), "nothing is left to save");
        let _ = std::fs::remove_dir_all(d);
    }

    /// A project saved in `file` holding one note, whose window has `typed` not applied yet.
    fn project_with_pending_note(file: &Path, typed: &str) -> (Project, CommentsState) {
        let mut p = Project::empty();
        let comment = projekt_graph::Comment::new(projekt_graph::CommentKind::Note, [0.0, 0.0], [220.0, 120.0]);
        p.history.apply(Command::AddComment { comment }).unwrap();
        p.save_under(file).unwrap();
        let mut comments = CommentsState::default();
        comments.edit(p.history.graph().comments().next().unwrap());
        comments.edit.as_mut().unwrap().text = typed.into();
        (p, comments)
    }

    fn note_text(p: &Project) -> String {
        p.history.graph().comments().next().unwrap().text.clone()
    }

    #[test]
    fn save_project_writes_the_note_and_the_name_being_typed() {
        let d = mcp_folder("save-pending-note");
        let file = d.join("a.projekt");
        let (mut p, mut comments) = project_with_pending_note(&file, "last words");
        let n = p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        let mut renaming = Some((n, "Backdrop".to_string()));
        let mut main = None;
        let mut h = host(&mut p, &mut main);
        h.comments = Some(&mut comments);
        h.renaming = Some(&mut renaming);
        h.save(None, false).unwrap();
        let written = Project::open(&file).unwrap();
        assert_eq!(note_text(&written), "last words");
        assert_eq!(written.history.graph().node(n).unwrap().name, "Backdrop");
        assert!(!p.modified(), "nothing is left to save");
        assert!(comments.edit.is_some(), "the window stays open");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn open_project_is_refused_while_a_note_is_being_typed() {
        let d = mcp_folder("open-pending-note");
        let other = d.join("b.projekt");
        Project::empty().save_under(&other).unwrap();
        let (mut p, mut comments) = project_with_pending_note(&d.join("a.projekt"), "last words");
        let mut main = None;
        let mut h = host(&mut p, &mut main);
        h.comments = Some(&mut comments);
        assert!(h.open(other).is_err(), "the typing is an unsaved change");
        assert!(!h.project_replaces);
        assert_eq!(note_text(&p), "last words");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn open_project_right_after_a_keystroke_is_refused_and_keeps_the_code() {
        let d = mcp_folder("open-pending-code");
        let other = d.join("b.projekt");
        Project::empty().save_under(&other).unwrap();
        let (mut p, n, mut windows) = project_with_pending_code(&d.join("a.projekt"), "// last text");
        let mut main = None;
        let mut h = host(&mut p, &mut main);
        h.code_windows = Some(&mut windows);
        assert!(h.open(other).is_err(), "the typing is an unsaved change");
        assert!(!h.project_replaces);
        assert_eq!(p.history.graph().node(n).and_then(|x| x.params.get("code")), Some(&ParamValue::Text("// last text".into())));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn undo_rejects_a_user_gesture_unless_forced() {
        let (mut p, mut main) = project_empty();
        // A move made on screen (user origin), then an MCP batch.
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        let id = p.history.graph().nodes().next().unwrap().id;
        p.history.apply(Command::MoveNode { node: id, position: [50.0, 60.0] }).unwrap();
        let mut h = host(&mut p, &mut main);
        let refusal = h.undo(false).unwrap_err();
        assert!(refusal.contains("user") && refusal.contains("force=true"), "{refusal}");
        assert_eq!(h.graph().graph.node(id).unwrap().position, [50.0, 60.0], "nothing was undone");
        let r = h.undo(true).unwrap();
        assert!(r.done);
        assert_eq!(h.graph().graph.node(id).unwrap().position, [0.0, 0.0]);
    }

    #[test]
    fn undo_reverts_an_mcp_change_without_force() {
        let (mut p, mut main) = project_empty();
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        let mut h = host(&mut p, &mut main);
        let r = h.apply(vec![McpCommand::AddNode {
            kind: "texture.color".into(),
            position: [0.0, 0.0],
            name: None,
            ref_: None,
            params: Default::default(),
        }]);
        assert!(r.is_ok());
        assert_eq!(h.graph().graph.nodes().count(), 2);
        assert!(h.undo(false).unwrap().done, "the last change comes from the MCP");
        assert_eq!(h.graph().graph.nodes().count(), 1, "only the MCP change is undone");
    }

    #[test]
    fn invalid_command_changes_nothing() {
        let (mut p, mut main) = project_empty();
        let mut h = host(&mut p, &mut main);
        let r = h.apply(vec![McpCommand::AddNode {
            kind: "n.nonexistent".into(),
            position: [0.0, 0.0],
            name: None,
            ref_: None,
            params: Default::default(),
        }]);
        assert!(r.is_err());
        assert_eq!(h.graph().graph.nodes().count(), 0);
        assert!(!h.graph().can_undo);
    }

    #[test]
    fn without_gpu_render_tools_answer_clearly() {
        let (mut p, mut main) = project_empty();
        let mut h = host(&mut p, &mut main);
        assert!(h.snapshot(None, 64).is_err());
        assert!(h.errors().note.is_some());
        assert!(h.channels(None).is_err());
        assert!(h.ableton().is_none());
    }

    #[test]
    fn parameter_value_goes_through_history() {
        let mut history = History::new(Graph::new());
        history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        let id = history.graph().nodes().next().unwrap().id;
        let mut p = Project::from_graph(history.graph().clone(), None);
        p.history = history;
        let mut main = None;
        let mut h = host(&mut p, &mut main);
        let r = h.apply(vec![McpCommand::SetParam {
            node: McpNode::Id(id.0),
            param: "color".into(),
            value: json!([0.0, 1.0, 0.0, 1.0]),
        }]);
        assert!(r.is_ok(), "{r:?}");
        let v = h.graph().graph.node(id).unwrap().params.get("color").cloned();
        assert!(matches!(v, Some(ParamValue::Color(_))), "{v:?}");
    }

    fn mcp_folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn save_project_rejects_a_file_not_projekt() {
        let d = mcp_folder("extension");
        let (mut p, mut main) = project_empty();
        let mut h = host(&mut p, &mut main);
        let target = d.join("note.txt");
        let refusal = h.save(Some(target.clone()), true).unwrap_err();
        assert!(refusal.contains(".projekt"), "{refusal}");
        assert!(!target.exists(), "nothing was written");
        assert!(h.save(Some(d.join("no-extension")), false).is_err());
        assert!(h.save(Some(d.join("UPPER.PROJEKT")), false).is_ok(), "the extension is case-insensitive");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn save_project_rejects_a_missing_parent_folder() {
        let d = mcp_folder("parent");
        let (mut p, mut main) = project_empty();
        let mut h = host(&mut p, &mut main);
        let folder = d.join("missing");
        let refusal = h.save(Some(folder.join("a.projekt")), false).unwrap_err();
        assert!(refusal.contains("does not exist"), "{refusal}");
        assert!(!folder.exists(), "the folder is not created");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn save_project_overwrites_another_file_only_with_overwrite() {
        let d = mcp_folder("overwrite");
        let other = d.join("other.projekt");
        Project::empty().save_under(&other).unwrap();
        let bytes = std::fs::read(&other).unwrap();
        let (mut p, mut main) = project_empty();
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        let mut h = host(&mut p, &mut main);
        let refusal = h.save(Some(other.clone()), false).unwrap_err();
        assert!(refusal.contains("overwrite=true"), "{refusal}");
        assert_eq!(std::fs::read(&other).unwrap(), bytes, "the existing file is intact");
        assert_eq!(h.save(Some(other.clone()), true).unwrap(), other);
        assert_ne!(std::fs::read(&other).unwrap(), bytes, "overwritten with overwrite=true");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn save_project_rewrites_the_open_project_without_overwrite() {
        let d = mcp_folder("open");
        let current = d.join("current.projekt");
        let (mut p, mut main) = project_empty();
        let mut h = host(&mut p, &mut main);
        h.save(Some(current.clone()), false).unwrap();
        assert_eq!(h.save(Some(current.clone()), false).unwrap(), current, "the open project is rewritten");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn open_project_rejects_a_file_not_projekt() {
        let d = mcp_folder("open-extension");
        let file = d.join("data.json");
        Project::empty().save_under(&d.join("ok.projekt")).unwrap();
        std::fs::copy(d.join("ok.projekt"), &file).unwrap();
        let (mut p, mut main) = project_empty();
        let mut h = host(&mut p, &mut main);
        let refusal = h.open(file).unwrap_err();
        assert!(refusal.contains(".projekt"), "{refusal}");
        assert!(!h.project_replaces, "the current project is intact");
        let _ = std::fs::remove_dir_all(d);
    }

    /// A folder with `scene.projekt`, whose `texture.image` reads `media/<image>` (relative),
    /// a flat image of `color`.
    fn project_with_media(folder: &Path, image: &str, color: [u8; 4]) -> (PathBuf, NodeId) {
        std::fs::create_dir_all(folder.join("media")).unwrap();
        image::RgbaImage::from_pixel(8, 8, image::Rgba(color)).save(folder.join("media").join(image)).unwrap();
        let mut history = History::new(Graph::new());
        let n = history.apply(Command::AddNode { kind: "texture.image".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        history.apply(Command::SetParam { node: n, param: "file".into(), value: ParamValue::Text(format!("media/{image}")) }).unwrap();
        let file = folder.join("scene.projekt");
        Project::from_graph(history.graph().clone(), None).save_under(&file).unwrap();
        (file, n)
    }

    /// Without any UI frame between the requests (hidden window), the live engine reads the
    /// relative paths of each opened project from its own folder.
    #[test]
    fn open_project_resolves_relative_paths_from_the_new_folder() {
        let Ok(mut engine) = Engine::new_headless() else { return };
        let d = mcp_folder("open-two-folders");
        // Different names: a folder left over from the first project would not find the second file.
        let (first, a) = project_with_media(&d.join("first"), "red.png", [255, 0, 0, 255]);
        let (second, b) = project_with_media(&d.join("second"), "blue.png", [0, 0, 255, 255]);
        let (mut p, mut main) = project_empty();
        let mut h = host(&mut p, &mut main);
        h.engine = Some(&mut engine);
        for (file, node, color) in [(first, a, [255, 0, 0, 255]), (second, b, [0, 0, 255, 255])] {
            h.open(file.clone()).unwrap();
            assert_eq!(h.engine.as_deref().unwrap().project_folder(), file.parent());
            let errors = h.errors();
            assert!(errors.errors.is_empty(), "{}: {:?}", file.display(), errors.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
            let image = h.engine.as_deref().unwrap().read_rgba8(node).unwrap();
            assert_eq!(image.get_pixel(image.width() / 2, image.height() / 2).0, color);
        }
        // CPU costs are there without any environment variable.
        let cpu = h.performance().unwrap()["cpu"].clone();
        assert!(cpu["evaluation_ms"]["max"].as_f64().is_some_and(|v| v > 0.0), "{cpu}");
        assert_eq!(cpu["nodes"][0]["node"], b.0);
        assert!(cpu["frame_ms"].is_null(), "no application frame here");
        // Saved under another folder: the engine follows.
        std::fs::create_dir_all(d.join("third")).unwrap();
        h.save(Some(d.join("third/scene.projekt")), false).unwrap();
        assert_eq!(engine.project_folder(), Some(d.join("third").as_path()));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn save_project_never_writes_a_scene_over_the_main_project() {
        let d = mcp_folder("scene-over-main");
        let main_file = d.join("main.projekt");
        let scene_file = d.join("scene.projekt");
        let (mut p, mut main) = project_empty();
        p.save_under(&main_file).unwrap();
        let mut scene = History::new(Graph::new());
        scene.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        crate::project::put_scene(&mut p, &mut main, Project::from_graph(scene.graph().clone(), Some(scene_file.clone())));
        p.save_under(&scene_file).unwrap();
        let bytes = std::fs::read(&main_file).unwrap();
        let mut h = host(&mut p, &mut main);
        for overwrite in [false, true] {
            assert!(h.save(Some(main_file.clone()), overwrite).is_err(), "overwrite={overwrite}");
            assert_eq!(std::fs::read(&main_file).unwrap(), bytes, "overwrite={overwrite}");
        }
        assert_eq!(h.save(None, false).unwrap(), scene_file);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn open_refused_after_recovering_unsaved_changes() {
        let d = mcp_folder("open-recovered");
        let file = d.join("a.projekt");
        let other = d.join("b.projekt");
        Project::empty().save_under(&file).unwrap();
        Project::empty().save_under(&other).unwrap();
        let config = crate::project::Configuration::at(d.join("config"));
        let mut edited = Project::open(&file).unwrap();
        edited.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        edited.write_autosave(&config).unwrap();

        let (mut p, _) = config.load_session();
        let mut main = None;
        let mut h = host(&mut p, &mut main);
        assert!(h.open(other.clone()).is_err(), "the session copy is the only one");
        assert_eq!(h.graph().graph.nodes().count(), 1);
        h.save(None, false).unwrap();
        assert_eq!(h.open(other.clone()).unwrap(), other, "accepted once saved");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn open_refused_if_the_current_project_is_modified() {
        // Own folder: `mcp_folder("open")` belongs to another test running in parallel.
        let d = mcp_folder("open-modified");
        let file = d.join("other.projekt");
        Project::empty().save_under(&file).unwrap();
        let (mut p, mut main) = project_empty();
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        let mut h = host(&mut p, &mut main);
        assert!(h.open(file.clone()).is_err(), "modified: refused");
        assert!(!h.project_replaces);
        h.save(Some(d.join("current.projekt")), false).unwrap();
        assert_eq!(h.open(file.clone()).unwrap(), file);
        assert!(h.project_replaces);
        assert_eq!(h.graph().graph.nodes().count(), 0, "the opened project replaced the current one");
        let _ = std::fs::remove_dir_all(d);
    }
}

#[cfg(test)]
mod subtitles_tests {
    use super::subtitles_details;

    #[test]
    fn subtitles_details_report_count_and_current_phrase() {
        let channels = vec![("line".to_string(), 2.0), ("count".to_string(), 12.0), ("time".to_string(), 8.5)];
        let d = subtitles_details(&channels, Some("Bonjour"));
        assert_eq!((d["count"].as_i64(), d["line"].as_i64(), d["current"].as_str()), (Some(12), Some(2), Some("Bonjour")));
        let d = subtitles_details(&[], None);
        assert_eq!((d["count"].as_i64(), d["line"].as_i64()), (Some(0), Some(-1)));
        assert!(d["current"].is_null());
    }
}
