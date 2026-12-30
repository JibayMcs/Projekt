//! Integration tests: a real rmcp client (streamable HTTP) calls each tool of a server
//! plugged into an in-memory host (real graph and History, headless render if a GPU is present).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use projekt_engine::Engine;
use projekt_graph::{Command, Graph, History, NodeId, registry};
use projekt_mcp::{
    McpCommand, PreviewRequest, SnapshotRequest, SubtitlesRequest, TransportRequest, PreviewState, GraphState, CommandError, NodeError, Host, Instant, NodeChannels,
    ErrorReport, HistoryResult, BatchResult, McpServer, undo_from_mcp, apply_commands, start,
    bounded_png, redo_from_mcp, channels_report, MemoryEntry, gpu_memory_json, memory_mb,
};
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, CallToolResult, ClientConfig, ContentBlock};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::{Value, json};

/// In-memory host: the graph is a real `History`, the render a headless engine.
struct MemoryHost {
    history: History,
    engine: Option<Engine>,
    info_gpu: String,
    /// File of the current project (target of `save_project` without a path).
    path: Option<PathBuf>,
    /// Examples folder (`list_examples`, `open_example`), absent by default.
    examples: Option<PathBuf>,
    /// Simulated preview mode and pause (`set_preview_mode`).
    preview: PreviewState,
}

/// Preview modes accepted by the real host (projekt-app), in toolbar order.
const PREVIEW_MODES: [&str; 4] = ["all", "output", "hover", "frozen"];

impl MemoryHost {
    fn new() -> Self {
        let (engine, info_gpu) = match Engine::new_headless() {
            Ok(mut e) => {
                e.set_resolution(64, 36);
                (Some(e), String::new())
            }
            Err(err) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => {
                (None, format!("rendering unavailable (PROJEKT_NO_GPU=1): {err}"))
            }
            Err(err) => panic!("no GPU adapter ({err}); set PROJEKT_NO_GPU=1 to skip rendering"),
        };
        let preview = PreviewState { mode: "hover".into(), modes: PREVIEW_MODES.iter().map(|m| m.to_string()).collect(), pause: false };
        Self { history: History::new(Graph::new()), engine, info_gpu, path: None, examples: None, preview }
    }

    fn evaluate(&mut self) -> Result<(), String> {
        let Some(e) = self.engine.as_mut() else { return Err(self.info_gpu.clone()) };
        let ids: Vec<NodeId> = self.history.graph().nodes().map(|n| n.id).collect();
        e.evaluate(self.history.graph(), 0.0, &ids).map(|_| ()).map_err(|e| e.to_string())
    }

    fn history_state(&self, done: bool) -> HistoryResult {
        HistoryResult {
            done,
            can_undo: self.history.can_undo(),
            can_redo: self.history.can_redo(),
            revision: self.history.graph().revision(),
        }
    }
}

impl Host for MemoryHost {
    fn graph(&mut self) -> GraphState {
        GraphState {
            path: self.path.clone(),
            graph: self.history.graph().clone(),
            current_component: None,
            can_undo: self.history.can_undo(),
            can_redo: self.history.can_redo(),
        }
    }

    fn apply(&mut self, commands: Vec<McpCommand>) -> Result<BatchResult, Vec<CommandError>> {
        apply_commands(&mut self.history, commands)
    }

    /// Simulated audio devices (the real host lists the ones of the machine).
    fn node_details(&mut self, node: NodeId) -> Option<Value> {
        let kind = self.history.graph().node(node)?.kind.clone();
        (kind == "audio.analysis").then(|| {
            projekt_mcp::audio_sources_json(&[
                ("system output".to_string(), "system output"),
                ("output: OUT 1-2 (BEHRINGER UMC 404HD 192k)".to_string(), "output captured in loopback"),
                ("IN 1-2 (BEHRINGER UMC 404HD 192k)".to_string(), "input"),
            ])
        })
    }

    fn errors(&mut self) -> ErrorReport {
        if let Err(note) = self.evaluate() {
            return ErrorReport { errors: vec![], warnings: vec![], note: Some(note) };
        }
        let e = self.engine.as_ref().unwrap();
        let report = |message: fn(&Engine, NodeId) -> Option<&str>| {
            self.history.graph()
                .nodes()
                .filter_map(|n| {
                    message(e, n.id).map(|m| NodeError {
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

    fn snapshot(&mut self, node: Option<NodeId>, max_size: u32) -> Result<Vec<u8>, String> {
        self.evaluate().map_err(|m| format!("snapshot failed: {m}"))?;
        let g = self.history.graph();
        let id = match node {
            Some(id) => id,
            None => {
                let output = g.nodes().find(|n| n.kind == "output.screen").ok_or("no output node in the graph")?;
                g.links().find(|l| l.to.node == output.id).map(|l| l.from.node).ok_or("the output is not connected to anything")?
            }
        };
        let img = self.engine.as_ref().unwrap().read_rgba8(id).map_err(|e| e.to_string())?;
        bounded_png(&img, max_size)
    }

    fn undo(&mut self, force: bool) -> Result<HistoryResult, String> {
        let was_done = undo_from_mcp(&mut self.history, force)?;
        Ok(self.history_state(was_done))
    }

    fn redo(&mut self, force: bool) -> Result<HistoryResult, String> {
        let was_done = redo_from_mcp(&mut self.history, force)?;
        Ok(self.history_state(was_done))
    }

    fn channels(&mut self, nodes: Option<Vec<NodeId>>) -> Result<Vec<NodeChannels>, String> {
        self.evaluate().map_err(|m| format!("channels unavailable: {m}"))?;
        let e = self.engine.as_ref().unwrap();
        channels_report(self.history.graph(), nodes.as_deref(), |n| e.channels(n).to_vec())
    }

    fn save(&mut self, path: Option<PathBuf>, _overwrite: bool) -> Result<PathBuf, String> {
        let target = path.or_else(|| self.path.clone()).ok_or("the project has no file")?;
        std::fs::write(&target, self.history.graph().to_json()).map_err(|e| e.to_string())?;
        self.path = Some(target.clone());
        Ok(target)
    }

    fn open(&mut self, path: PathBuf) -> Result<PathBuf, String> {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("play from {} : {e}", path.display()))?;
        let g = Graph::from_json(&text).map_err(|e| e.to_string())?;
        self.history = History::new(g);
        self.path = Some(path.clone());
        Ok(path)
    }

    fn ableton(&mut self) -> Option<Value> {
        Some(json!({ "tempo": 120.0 }))
    }

    /// Separate render: a fresh engine, like the real host, without touching the visible engine.
    fn snapshot_at(&mut self, d: SnapshotRequest) -> Result<Vec<u8>, String> {
        let mut e = Engine::new_headless().map_err(|err| format!("render failed: {err}"))?;
        e.set_resolution(64, 36);
        let g = self.history.graph();
        let target = match d.node {
            Some(n) => n,
            None => g.nodes().find(|n| n.kind == "output.screen").map(|n| n.id).ok_or("no output node")?,
        };
        let time = match d.instant {
            Instant::Time(t) => t,
            Instant::Position(p) => (p * 60.0 / 120.0) as f32,
        };
        e.evaluate(g, time, &[target]).map_err(|err| err.to_string())?;
        let img = e.read_rgba8(target).map_err(|err| err.to_string())?;
        bounded_png(&img, d.max_size)
    }

    /// The transport is an echo here: the real engine (`audio.player`) is tested separately.
    fn transport(&mut self, d: TransportRequest) -> Result<Value, String> {
        Ok(json!({ "node": d.node.0, "action": d.action.command(), "position": d.position }))
    }

    /// Same logic as the real host: the shared functions of the engine, on the file of the node.
    fn subtitles(&mut self, d: SubtitlesRequest) -> Result<Value, String> {
        let edits: Vec<projekt_engine::subtitles::CueEdit> = d
            .edits
            .into_iter()
            .map(|e| projekt_engine::subtitles::CueEdit { index: e.index, start: e.start, end: e.end, text: e.text })
            .collect();
        let folder = self.path.as_deref().and_then(|p| p.parent());
        projekt_engine::subtitles::edit_node_json(self.history.graph(), d.node, folder, &edits, d.shift)
    }

    /// Same shape as the application's report: only the `gpu_memory` part, from the engine.
    fn performance(&mut self) -> Result<Value, String> {
        let Some(engine) = self.engine.as_ref() else { return Err(self.info_gpu.clone()) };
        let memory = engine.gpu_memory();
        let entries: Vec<MemoryEntry> = memory
            .nodes
            .iter()
            .filter_map(|m| {
                let n = self.history.graph().node(m.node)?;
                Some(MemoryEntry { node: m.node, name: n.name.clone(), kind: n.kind.clone(), bytes: m.bytes })
            })
            .collect();
        Ok(json!({ "gpu_memory": gpu_memory_json(memory.total(), memory.pool, &entries) }))
    }

    fn examples_folder(&self) -> Option<PathBuf> {
        self.examples.clone()
    }

    /// Same rule as the real host: an unknown mode is refused and nothing changes.
    fn preview(&mut self, d: PreviewRequest) -> Result<PreviewState, String> {
        let mut next = self.preview.clone();
        if let Some(name) = d.mode {
            if !PREVIEW_MODES.contains(&name.as_str()) {
                return Err(format!("unknown preview mode \"{name}\" (values: {})", PREVIEW_MODES.join(", ")));
            }
            next.mode = name;
        }
        if let Some(pause) = d.pause {
            next.pause = pause;
        }
        self.preview = next.clone();
        Ok(next)
    }
}

/// A host without Ableton (default behavior of the trait).
struct HostWithoutAbleton(MemoryHost);
impl Host for HostWithoutAbleton {
    fn graph(&mut self) -> GraphState {
        self.0.graph()
    }
    fn apply(&mut self, c: Vec<McpCommand>) -> Result<BatchResult, Vec<CommandError>> {
        self.0.apply(c)
    }
    fn errors(&mut self) -> ErrorReport {
        self.0.errors()
    }
    fn snapshot(&mut self, n: Option<NodeId>, t: u32) -> Result<Vec<u8>, String> {
        self.0.snapshot(n, t)
    }
    fn undo(&mut self, force: bool) -> Result<HistoryResult, String> {
        self.0.undo(force)
    }
    fn redo(&mut self, force: bool) -> Result<HistoryResult, String> {
        self.0.redo(force)
    }
    fn channels(&mut self, n: Option<Vec<NodeId>>) -> Result<Vec<NodeChannels>, String> {
        self.0.channels(n)
    }
    fn save(&mut self, c: Option<PathBuf>, overwrite: bool) -> Result<PathBuf, String> {
        self.0.save(c, overwrite)
    }
    fn open(&mut self, c: PathBuf) -> Result<PathBuf, String> {
        self.0.open(c)
    }
}

struct Bench {
    client: rmcp::service::RunningService<rmcp::RoleClient, ClientConfig>,
    _server: McpServer,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    gpu: bool,
}

impl Drop for Bench {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

async fn bench(sans_ableton: bool) -> Bench {
    bench_with(sans_ableton, |_| {}).await
}

/// Like [`bench`], with `prepare` applied to the graph before the first call: a change made
/// this way has the user as its origin (it did not go through the MCP).
async fn bench_with(sans_ableton: bool, prepare: impl FnOnce(&mut History) + Send + 'static) -> Bench {
    bench_host(sans_ableton, move |h| prepare(&mut h.history)).await
}

/// Like [`bench`], with `configure` applied to the in-memory host (history, examples folder...).
async fn bench_host(sans_ableton: bool, configure: impl FnOnce(&mut MemoryHost) + Send + 'static) -> Bench {
    let (serveur, pont) = start(0).expect("serveur MCP");
    let stop = Arc::new(AtomicBool::new(false));
    let (tx_gpu, rx_gpu) = std::sync::mpsc::channel();
    let a = stop.clone();
    let thread = std::thread::spawn(move || {
        let mut host = MemoryHost::new();
        configure(&mut host);
        tx_gpu.send(host.engine.is_some()).unwrap();
        let mut host: Box<dyn Host> = if sans_ableton { Box::new(HostWithoutAbleton(host)) } else { Box::new(host) };
        while !a.load(Ordering::SeqCst) {
            pont.process_one(host.as_mut(), Duration::from_millis(20));
        }
    });
    let gpu = rx_gpu.recv().unwrap();
    let transport =
        StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig::with_uri(serveur.url()));
    let client = ClientConfig::default().serve(transport).await.expect("client MCP");
    Bench { client, _server: serveur, stop, thread: Some(thread), gpu }
}

async fn call(b: &Bench, outil: &str, args: Value) -> CallToolResult {
    let mut p = CallToolRequestParams::new(outil.to_string());
    if let Value::Object(m) = args {
        p = p.with_arguments(m);
    }
    b.client.call_tool(p).await.unwrap_or_else(|e| panic!("{outil} : {e}"))
}

fn json_of(r: &CallToolResult) -> Value {
    match &r.content[0] {
        ContentBlock::Text(t) => serde_json::from_str(&t.text).unwrap_or_else(|_| panic!("JSON expected : {}", t.text)),
        other => panic!("text expected, got {other:?}"),
    }
}

fn is_error(r: &CallToolResult) -> bool {
    r.is_error == Some(true)
}

/// The wakeup is called on each request (it wakes the interface, even minimized), and `get_graph`
/// returns the project file and the process id, so that a client knows which instance it talks to.
/// instance il parle.
#[tokio::test(flavor = "multi_thread")]
async fn wakeup_is_called_and_get_graph_reports_project_and_process() {
    let wakeups = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = wakeups.clone();
    let wakeup: projekt_mcp::Wakeup = Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    let (serveur, pont) = projekt_mcp::start_with_wakeup(0, wakeup).expect("serveur MCP");
    let stop = Arc::new(AtomicBool::new(false));
    let a = stop.clone();
    let thread = std::thread::spawn(move || {
        let mut host = MemoryHost::new();
        host.path = Some(PathBuf::from("/tmp/essai.projekt"));
        while !a.load(Ordering::SeqCst) {
            pont.process_one(&mut host, Duration::from_millis(20));
        }
    });
    let transport =
        StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig::with_uri(serveur.url()));
    let client = ClientConfig::default().serve(transport).await.expect("client MCP");
    let b = Bench { client, _server: serveur, stop, thread: Some(thread), gpu: true };
    let r = json_of(&call(&b, "get_graph", json!({})).await);
    assert_eq!(r["project"], json!("/tmp/essai.projekt"));
    assert_eq!(r["pid"], json!(std::process::id()));
    assert!(wakeups.load(Ordering::SeqCst) >= 1, "the wakeup was not called");
}

async fn graph(b: &Bench) -> Value {
    json_of(&call(b, "get_graph", json!({})).await)["graph"].clone()
}

fn node_count(g: &Value) -> usize {
    g["nodes"].as_object().map_or(0, |m| m.len())
}

const WGSL_OK: &str = "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(1.0, 0.0, 1.0, 1.0); }";

#[tokio::test(flavor = "multi_thread")]
async fn lists_the_tools() {
    let b = bench(false).await;
    let names: Vec<String> = b.client.list_all_tools().await.unwrap().into_iter().map(|t| t.name.to_string()).collect();
    for expected in [
        "describe_capabilities", "get_graph", "apply_commands", "arrange_nodes", "create_shader", "get_errors", "snapshot", "undo",
        "redo", "get_ableton", "get_channels", "save_project", "open_project", "describe_node", "set_params", "connect",
        "disconnect", "group_nodes", "ungroup", "expose_param", "list_examples", "open_example", "snapshot_at", "transport",
        "create_scene_3d", "projectors", "set_preview_mode", "get_performance", "panels",
    ] {
        assert!(names.iter().any(|n| n == expected), "outil manquant : {expected} dans {names:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn describe_capabilities_comes_from_the_registry() {
    let b = bench(false).await;
    let r = json_of(&call(&b, "describe_capabilities", json!({})).await);
    let types = r["node_types"].as_array().unwrap();
    assert_eq!(types.len(), registry().list().count());
    let shader = types.iter().find(|t| t["id"] == "texture.shader").expect("texture.shader");
    assert_eq!(shader["category"], "Texture");
    assert!(shader["params"].as_array().unwrap().iter().any(|p| p["id"] == "code"));
    assert!(shader["inputs"].as_array().unwrap().iter().any(|p| p["name"] == "a"));
    assert!(r["commands"]["add_node"].is_object());
}

#[tokio::test(flavor = "multi_thread")]
async fn get_graph_empty_graph() {
    let b = bench(false).await;
    let r = json_of(&call(&b, "get_graph", json!({})).await);
    assert_eq!(node_count(&r["graph"]), 0);
    assert!(r["current_component"].is_null());
    assert_eq!(r["can_undo"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn apply_commands_creates_connects_and_sets() {
    let b = bench(false).await;
    let r = call(
        &b,
        "apply_commands",
        json!({"commands": [
            {"op": "add_node", "kind": "texture.color", "ref": "c", "params": {"color": [1.0, 0.0, 0.2, 1.0]}},
            {"op": "add_node", "kind": "output.screen", "ref": "s", "position": [200.0, 0.0]},
            {"op": "connect", "from": {"node": "c", "port": "output"}, "to": {"node": "s", "port": "input"}},
            {"op": "set_param", "node": "c", "param": "color", "value": [0.0, 1.0, 0.0, 1.0]},
            {"op": "rename_node", "node": "c", "name": "Fond"}
        ]}),
    )
    .await;
    assert!(!is_error(&r), "{r:?}");
    let j = json_of(&r);
    assert_eq!(j["applied"], true);
    let ids = j["created_ids"].as_array().unwrap();
    assert_eq!(ids.len(), 2);
    assert_eq!(ids[0]["ref"], "c");
    let g = graph(&b).await;
    assert_eq!(node_count(&g), 2);
    let c = &g["nodes"][ids[0]["id"].as_u64().unwrap().to_string()];
    assert_eq!(c["name"], "Fond");
    assert_eq!(c["params"]["color"], json!({"Color": [0.0, 1.0, 0.0, 1.0]}));
    assert_eq!(g["links"].as_array().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn apply_commands_is_atomic() {
    let b = bench(false).await;
    let r = call(
        &b,
        "apply_commands",
        json!({"commands": [
            {"op": "add_node", "kind": "texture.color", "ref": "c"},
            {"op": "set_param", "node": "c", "param": "inexistant", "value": 1.0},
            {"op": "add_node", "kind": "type.inconnu"},
            {"op": "connect", "from": {"node": "c", "port": "output"}, "to": {"node": 999, "port": "input"}}
        ]}),
    )
    .await;
    assert!(is_error(&r));
    let j = json_of(&r);
    assert_eq!(j["applied"], false);
    let indices: Vec<u64> = j["errors"].as_array().unwrap().iter().map(|e| e["index"].as_u64().unwrap()).collect();
    assert_eq!(indices, vec![1, 2, 3]);
    // Nothing was applied, not even the valid command, and nothing to undo.
    let all_state = json_of(&call(&b, "get_graph", json!({})).await);
    assert_eq!(node_count(&all_state["graph"]), 0);
    assert_eq!(all_state["can_undo"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn out_of_range_value_refused() {
    let b = bench(false).await;
    let r = call(
        &b,
        "apply_commands",
        json!({"commands": [{"op": "add_node", "kind": "texture.color", "params": {"color": "rouge"}}]}),
    )
    .await;
    assert!(is_error(&r));
    assert_eq!(node_count(&graph(&b).await), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn modulation_bound_then_unbound() {
    let b = bench(false).await;
    let r = json_of(
        &call(
            &b,
            "apply_commands",
            json!({"commands": [
                {"op": "add_node", "kind": "value.lfo", "ref": "l"},
                {"op": "add_node", "kind": "texture.noise", "ref": "n"},
                {"op": "bind_modulation", "node": "n", "param": "scale", "source": "l", "channel": "value", "scale": 2.0}
            ]}),
        )
        .await,
    );
    assert_eq!(r["applied"], true, "{r}");
    let g = graph(&b).await;
    let n = g["nodes"].as_object().unwrap().values().find(|n| n["kind"] == "texture.noise").unwrap();
    assert_eq!(n["bindings"]["scale"]["channel"], "value");
    let r = json_of(
        &call(
            &b,
            "apply_commands",
            json!({"commands": [{"op": "unbind_modulation", "node": n["id"], "param": "scale"}]}),
        )
        .await,
    );
    assert_eq!(r["applied"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn expression_set_read_and_removed() {
    let b = bench(false).await;
    let j = json_of(
        &call(
            &b,
            "apply_commands",
            json!({"commands": [
                {"op": "add_node", "kind": "value.lfo", "ref": "l", "name": "LFO"},
                {"op": "add_node", "kind": "texture.color", "ref": "c"},
                {"op": "set_expression", "node": "c", "param": "color.r", "expression": "ch(\"LFO\", \"value\") * 0.5"},
                {"op": "set_expression", "node": "c", "param": "tex_resolution", "expression": "value + oops"}
            ]}),
        )
        .await,
    );
    let ids = batch_ids(&j);
    let (l, c) = (ids[0], ids[1]);
    let of = |d: &Value, id: &str| d["params"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap().clone();
    let d = json_of(&call(&b, "describe_node", json!({"node": c})).await);
    assert_eq!(
        of(&d, "color")["component_expressions"]["color.r"],
        json!({"text": "ch(\"LFO\", \"value\") * 0.5", "sources": [{"name": "LFO", "node": l}]})
    );
    assert_eq!(of(&d, "tex_resolution")["expression"]["text"], "value + oops");
    // The bad formula is a warning, not an error (nothing to check without rendering).
    let r = json_of(&call(&b, "get_errors", json!({})).await);
    assert_eq!(r["errors"], json!([]));
    if r["note"].is_null() {
        assert!(r["warnings"][0]["message"].as_str().unwrap().contains("oops"), "{r}");
        assert!(d["warning"].as_str().unwrap().contains("oops"), "{d}");
    }

    // Refused with a message, nothing applied.
    for expression in ["ch(\"Nope\", \"x\")", "ch(name, \"x\")", ""] {
        let set = json!({"commands": [{"op": "set_expression", "node": c, "param": "color.g", "expression": expression}]});
        assert!(is_error(&call(&b, "apply_commands", set).await), "{expression}");
    }
    let remove = json!({"commands": [{"op": "remove_expression", "node": c, "param": "color.r"}]});
    assert_eq!(json_of(&call(&b, "apply_commands", remove).await)["applied"], true);
    let d = json_of(&call(&b, "describe_node", json!({"node": c})).await);
    assert!(of(&d, "color").get("component_expressions").is_none(), "{d}");
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_and_redo_revert_a_whole_batch() {
    let b = bench(false).await;
    call(
        &b,
        "apply_commands",
        json!({"commands": [
            {"op": "add_node", "kind": "texture.color", "ref": "c"},
            {"op": "add_node", "kind": "output.screen", "ref": "s"},
            {"op": "connect", "from": {"node": "c", "port": "output"}, "to": {"node": "s", "port": "input"}}
        ]}),
    )
    .await;
    assert_eq!(node_count(&graph(&b).await), 2);

    let u = json_of(&call(&b, "undo", json!({})).await);
    assert_eq!(u["done"], true);
    assert_eq!(u["can_redo"], true);
    assert_eq!(node_count(&graph(&b).await), 0);

    let r = json_of(&call(&b, "redo", json!({})).await);
    assert_eq!(r["done"], true);
    let g = graph(&b).await;
    assert_eq!(node_count(&g), 2);
    assert_eq!(g["links"].as_array().unwrap().len(), 1);

    // Nothing left to redo.
    call(&b, "undo", json!({})).await;
    call(&b, "redo", json!({})).await;
    let again = json_of(&call(&b, "redo", json!({})).await);
    assert_eq!(again["done"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_without_history() {
    let b = bench(false).await;
    let u = json_of(&call(&b, "undo", json!({})).await);
    assert_eq!(u["done"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn create_shader_wgsl_valid_and_invalid() {
    let b = bench(false).await;
    let ok = call(&b, "create_shader", json!({"language": "wgsl", "code": WGSL_OK, "name": "Magenta"})).await;
    assert!(!is_error(&ok), "{ok:?}");
    let ok = json_of(&ok);
    assert_eq!(ok["created"], true);
    assert!(ok["error"].is_null(), "{ok}");
    let g = graph(&b).await;
    let node = &g["nodes"][ok["id"].as_u64().unwrap().to_string()];
    assert_eq!(node["kind"], "texture.shader");
    assert_eq!(node["name"], "Magenta");
    assert_eq!(node["params"]["code"], json!({"Text": WGSL_OK}));

    let ko = json_of(&call(&b, "create_shader", json!({"language": "wgsl", "code": "fn image( {"})).await);
    assert_eq!(ko["created"], true);
    if b.gpu {
        assert!(ko["error"].as_str().is_some_and(|e| !e.is_empty()), "error from compilation attendue : {ko}");
    } else {
        assert!(ko["note"].is_string(), "{ko}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn create_shader_glsl() {
    let b = bench(false).await;
    let j = json_of(
        &call(
            &b,
            "create_shader",
            json!({"language": "glsl", "code": "vec4 image(vec2 uv, float t) { return vec4(uv, 0.0, 1.0); }"}),
        )
        .await,
    );
    assert_eq!(j["created"], true);
    assert!(j["error"].is_null(), "{j}");
    let g = graph(&b).await;
    assert_eq!(g["nodes"][j["id"].as_u64().unwrap().to_string()]["kind"], "texture.glsl");
}

#[tokio::test(flavor = "multi_thread")]
async fn create_shader_material() {
    let b = bench(false).await;
    let code = "fn material(s: Surface) -> vec4<f32> { return s.couleur; }";
    let j = json_of(&call(&b, "create_shader", json!({"language": "material", "code": code, "name": "Matiere"})).await);
    assert_eq!(j["created"], true);
    let g = graph(&b).await;
    let node = &g["nodes"][j["id"].as_u64().unwrap().to_string()];
    assert_eq!(node["kind"], "geometry.shader_material");
    assert_eq!(node["params"]["code"], json!({"Text": code}));
}

#[tokio::test(flavor = "multi_thread")]
async fn create_shader_compute() {
    let b = bench(false).await;
    let code = "fn compute(id: vec3<u32>) { textureStore(output, id.xy, vec4<f32>(1.0)); }";
    let j = json_of(&call(&b, "create_shader", json!({"language": "compute", "code": code})).await);
    assert_eq!(j["created"], true);
    assert!(j["error"].is_null(), "{j}");
    let g = graph(&b).await;
    let node = &g["nodes"][j["id"].as_u64().unwrap().to_string()];
    assert_eq!(node["kind"], "texture.compute");
    assert_eq!(node["params"]["code"], json!({"Text": code}));
    // The contract is described.
    let r = json_of(&call(&b, "describe_capabilities", json!({})).await);
    let help = r["compute_shader"].as_str().expect("contract of the compute shader");
    for name in ["fn compute(id: vec3<u32>)", "state", "previous", "output", "pass_index", "frame", "channel(i)"] {
        assert!(help.contains(name), "{name}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn get_errors_reports_per_node() {
    let b = bench(false).await;
    let empty = json_of(&call(&b, "get_errors", json!({})).await);
    assert!(empty["errors"].as_array().unwrap().is_empty());
    let ko = json_of(&call(&b, "create_shader", json!({"language": "wgsl", "code": "not wgsl"})).await);
    let r = json_of(&call(&b, "get_errors", json!({})).await);
    if b.gpu {
        let e = r["errors"].as_array().unwrap();
        assert_eq!(e.len(), 1, "{r}");
        assert_eq!(e[0]["node"], ko["id"]);
        assert_eq!(e[0]["kind"], "texture.shader");
    } else {
        assert!(r["note"].is_string());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn snapshot_returns_a_bounded_png_image() {
    let b = bench(false).await;
    let j = json_of(
        &call(
            &b,
            "apply_commands",
            json!({"commands": [
                {"op": "add_node", "kind": "texture.color", "ref": "c", "params": {"color": [1.0, 0.0, 0.0, 1.0]}},
                {"op": "add_node", "kind": "output.screen", "ref": "s"},
                {"op": "connect", "from": {"node": "c", "port": "output"}, "to": {"node": "s", "port": "input"}}
            ]}),
        )
        .await,
    );
    let id = j["created_ids"][0]["id"].as_u64().unwrap();
    if !b.gpu {
        let r = call(&b, "snapshot", json!({"node": id})).await;
        assert!(is_error(&r));
        let m = json_of(&r)["error"].as_str().unwrap().to_string();
        assert!(m.contains("snapshot failed"), "{m}");
        return;
    }
    for (args, largeur_max) in [(json!({"node": id}), 64), (json!({}), 64), (json!({"node": id, "max_size": 16}), 16)] {
        let r = call(&b, "snapshot", args).await;
        assert!(!is_error(&r), "{r:?}");
        let ContentBlock::Image(img) = &r.content[0] else { panic!("image attendue : {:?}", r.content[0]) };
        assert_eq!(img.mime_type, "image/png");
        use base64::Engine as _;
        let octets = base64::engine::general_purpose::STANDARD.decode(&img.data).unwrap();
        let png = image::load_from_memory(&octets).unwrap().to_rgba8();
        assert_eq!(png.width().max(png.height()), largeur_max);
        assert_eq!(png.get_pixel(0, 0).0, [255, 0, 0, 255]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn snapshot_without_output_is_a_clear_error() {
    let b = bench(false).await;
    let r = call(&b, "snapshot", json!({})).await;
    assert!(is_error(&r));
    assert!(json_of(&r)["error"].as_str().is_some_and(|m| !m.is_empty()));
}

#[tokio::test(flavor = "multi_thread")]
async fn get_ableton_available_or_not() {
    let b = bench(false).await;
    let j = json_of(&call(&b, "get_ableton", json!({})).await);
    assert_eq!(j["available"], true);
    assert_eq!(j["ableton"]["tempo"], 120.0);

    let b = bench(true).await;
    let j = json_of(&call(&b, "get_ableton", json!({})).await);
    assert_eq!(j["available"], false);
}

#[test]
fn default_port_and_variable() {
    assert_eq!(projekt_mcp::DEFAULT_PORT, 47811);
    assert_eq!(projekt_mcp::port_from(None), 47811);
    assert_eq!(projekt_mcp::port_from(Some("5000")), 5000);
    assert_eq!(projekt_mcp::port_from(Some("not a port")), 47811);
}

#[tokio::test(flavor = "multi_thread")]
async fn get_performance_estimates_the_gpu_memory_of_the_textures() {
    let b = bench_host(false, |h| {
        for _ in 0..2 {
            h.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        }
        h.evaluate().unwrap();
    })
    .await;
    let r = json_of(&call(&b, "get_performance", json!({})).await);
    let memory = &r["gpu_memory"];
    // Two outputs of 64x36 (the test resolution) in Rgba16Float, 8 bytes per pixel; nothing in the pool.
    let one = 64 * 36 * 8;
    assert!((memory["total_mb"].as_f64().unwrap() - memory_mb(2 * one)).abs() < 1e-9, "{memory}");
    assert_eq!(memory["pool_mb"], 0.0);
    let top = memory["top_nodes"].as_array().unwrap();
    assert_eq!(top.len(), 2, "{memory}");
    for t in top {
        assert_eq!(t["type"], "texture.color");
        assert!((t["mb"].as_f64().unwrap() - memory_mb(one)).abs() < 1e-9, "{t}");
        assert!(t["node"].as_u64().is_some() && t["name"].is_string(), "{t}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_rejects_a_user_gesture_without_force() {
    let b = bench_with(false, |h| {
        h.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
    })
    .await;
    assert_eq!(node_count(&graph(&b).await), 1);
    let r = call(&b, "undo", json!({})).await;
    assert!(is_error(&r), "{r:?}");
    let msg = json_of(&r)["error"].as_str().unwrap_or_default().to_string();
    assert!(msg.contains("user") && msg.contains("force=true"), "{msg}");
    assert_eq!(node_count(&graph(&b).await), 1, "nothing was undone");
    let forced = json_of(&call(&b, "undo", json!({"force": true})).await);
    assert_eq!(forced["done"], true, "{forced}");
    assert_eq!(node_count(&graph(&b).await), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_and_redo_revert_an_mcp_change_without_force() {
    let b = bench(false).await;
    call(&b, "apply_commands", json!({"commands": [{"op": "add_node", "kind": "texture.color"}]})).await;
    let undone = json_of(&call(&b, "undo", json!({})).await);
    assert_eq!(undone["done"], true, "{undone}");
    assert_eq!(node_count(&graph(&b).await), 0);
    let redone = json_of(&call(&b, "redo", json!({})).await);
    assert_eq!(redone["done"], true, "{redone}");
    assert_eq!(node_count(&graph(&b).await), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn get_channels_reads_channels_nodes_and_rejects_the_others() {
    let b = bench(false).await;
    let j = json_of(
        &call(
            &b,
            "apply_commands",
            json!({"commands": [
                {"op": "add_node", "kind": "value.lfo", "ref": "lfo", "name": "LFO grave"},
                {"op": "add_node", "kind": "audio.analysis", "ref": "an", "name": "Analyse"},
                {"op": "add_node", "kind": "texture.color", "ref": "c"}
            ]}),
        )
        .await,
    );
    let (lfo, analyse, color) = (
        j["created_ids"][0]["id"].as_u64().unwrap(),
        j["created_ids"][1]["id"].as_u64().unwrap(),
        j["created_ids"][2]["id"].as_u64().unwrap(),
    );
    if !b.gpu {
        assert!(is_error(&call(&b, "get_channels", json!({})).await));
        return;
    }
    let r = json_of(&call(&b, "get_channels", json!({})).await);
    let nodes = r["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 2, "only the Channels nodes are listed: {r}");
    let lfo_n = nodes.iter().find(|n| n["id"] == lfo).expect("LFO listed");
    assert_eq!(lfo_n["name"], "LFO grave");
    assert_eq!(lfo_n["kind"], "value.lfo");
    assert_eq!(lfo_n["channels"][0]["name"], "value");
    assert!(lfo_n["channels"][0]["value"].is_number(), "{lfo_n}");
    // audio.analysis is listed, but only has channels with an open audio input.
    let analyse_n = nodes.iter().find(|n| n["id"] == analyse).expect("analysis listed");
    assert_eq!(analyse_n["name"], "Analyse");
    assert!(analyse_n["channels"].is_array());
    let single = json_of(&call(&b, "get_channels", json!({"nodes": [lfo]})).await);
    assert_eq!(single["nodes"].as_array().unwrap().len(), 1);
    assert!(is_error(&call(&b, "get_channels", json!({"nodes": [color]})).await));
    assert!(is_error(&call(&b, "get_channels", json!({"nodes": [999999]})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn snapshot_of_an_unconnected_node_returns_an_image() {
    let b = bench(false).await;
    let j = json_of(
        &call(&b, "apply_commands", json!({"commands": [{"op": "add_node", "kind": "texture.color", "ref": "c", "params": {"color": [0.0, 1.0, 0.0, 1.0]}}]}))
            .await,
    );
    let id = j["created_ids"][0]["id"].as_u64().unwrap();
    if !b.gpu {
        return;
    }
    let r = call(&b, "snapshot", json!({"node": id, "max_size": 16})).await;
    assert!(!is_error(&r), "{r:?}");
    let ContentBlock::Image(img) = &r.content[0] else { panic!("image attendue : {:?}", r.content[0]) };
    use base64::Engine as _;
    let octets = base64::engine::general_purpose::STANDARD.decode(&img.data).unwrap();
    let png = image::load_from_memory(&octets).unwrap().to_rgba8();
    assert_eq!(png.get_pixel(0, 0).0, [0, 255, 0, 255]);
}

#[tokio::test(flavor = "multi_thread")]
async fn save_project_and_open_project_go_through_the_file() {
    let folder = std::env::temp_dir().join(format!("projekt-mcp-save-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("project.projekt");
    let b = bench(false).await;
    call(&b, "apply_commands", json!({"commands": [{"op": "add_node", "kind": "texture.color"}]})).await;
    let saved = json_of(&call(&b, "save_project", json!({"path": file.to_string_lossy()})).await);
    assert_eq!(saved["saved"], true, "{saved}");
    assert!(file.exists());
    // Without a path: the file of the current project.
    assert!(!is_error(&call(&b, "save_project", json!({})).await));

    // Opening a missing file is an error; opening the written file gives back its graph.
    let absent = folder.join("absent.projekt");
    assert!(is_error(&call(&b, "open_project", json!({"path": absent.to_string_lossy()})).await));
    call(&b, "undo", json!({"force": true})).await;
    assert_eq!(node_count(&graph(&b).await), 0);
    let opened = call(&b, "open_project", json!({"path": file.to_string_lossy()})).await;
    assert!(!is_error(&opened), "{opened:?}");
    assert_eq!(node_count(&graph(&b).await), 1);
    let _ = std::fs::remove_dir_all(folder);
}

/// Ids created by a batch (in the order of the `add_node` or `group` commands).
fn batch_ids(j: &Value) -> Vec<u64> {
    j["created_ids"].as_array().unwrap().iter().map(|c| c["id"].as_u64().unwrap()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn describe_node_describes_params_ports_and_modulation() {
    let b = bench(false).await;
    let j = json_of(
        &call(
            &b,
            "apply_commands",
            json!({"commands": [
                {"op": "add_node", "kind": "value.lfo", "ref": "l"},
                {"op": "add_node", "kind": "geometry.transform", "ref": "t"},
                {"op": "add_node", "kind": "texture.color", "ref": "c"},
                {"op": "add_node", "kind": "output.screen", "ref": "s"},
                {"op": "connect", "from": {"node": "c", "port": "output"}, "to": {"node": "s", "port": "input"}},
                {"op": "bind_modulation", "node": "t", "param": "position_x", "source": "l", "channel": "value", "scale": 2.0}
            ]}),
        )
        .await,
    );
    let ids = batch_ids(&j);
    let (l, t, c, s) = (ids[0], ids[1], ids[2], ids[3]);

    let d = json_of(&call(&b, "describe_node", json!({"node": t})).await);
    assert_eq!(d["kind"], "geometry.transform");
    assert_eq!(d["kind_label"], "Transformation 3D");
    let px = d["params"].as_array().unwrap().iter().find(|p| p["id"] == "position_x").expect("position_x");
    assert_eq!(px["min"], -1000.0);
    assert_eq!(px["max"], 1000.0);
    assert_eq!(px["value"], 0.0);
    assert_eq!(px["modulation"]["source"], l);
    assert_eq!(px["modulation"]["channel"], "value");
    assert_eq!(px["modulation"]["scale"], 2.0);
    let input = d["inputs"].as_array().unwrap().iter().find(|p| p["name"] == "input").expect("input");
    assert!(input["connected"].is_null(), "input not connected: {input}");

    let dc = json_of(&call(&b, "describe_node", json!({"node": c})).await);
    let output = dc["outputs"].as_array().unwrap().iter().find(|p| p["name"] == "output").expect("output");
    assert_eq!(output["connected_to"], json!([format!("{s}.input")]));
    assert!(dc["error"].is_null(), "{dc}");

    let ds = json_of(&call(&b, "describe_node", json!({"node": s})).await);
    let input_s = ds["inputs"].as_array().unwrap().iter().find(|p| p["name"] == "input").expect("input");
    assert_eq!(input_s["connected"], format!("{c}.output"));

    // A Channels node gives its channels, or the reason why it cannot read them.
    let dl = json_of(&call(&b, "describe_node", json!({"node": l})).await);
    assert!(dl.get("channels").is_some() || dl.get("channels_error").is_some(), "{dl}");
    assert!(is_error(&call(&b, "describe_node", json!({"node": 999999})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn set_params_sets_several_params_in_a_single_undo() {
    let b = bench(false).await;
    let j = json_of(
        &call(
            &b,
            "apply_commands",
            json!({"commands": [
                {"op": "add_node", "kind": "texture.color", "ref": "c"},
                {"op": "add_node", "kind": "geometry.transform", "ref": "t"}
            ]}),
        )
        .await,
    );
    let ids = batch_ids(&j);
    let (c, t) = (ids[0], ids[1]);
    let r = json_of(
        &call(
            &b,
            "set_params",
            json!({"settings": [
                {"node": c, "param": "color", "value": [0.0, 1.0, 0.0, 1.0]},
                {"node": t, "param": "position_x", "value": 3.5}
            ]}),
        )
        .await,
    );
    assert_eq!(r["applied"], true, "{r}");
    let g = graph(&b).await;
    assert_eq!(g["nodes"][c.to_string()]["params"]["color"], json!({"Color": [0.0, 1.0, 0.0, 1.0]}));
    assert_eq!(g["nodes"][t.to_string()]["params"]["position_x"], json!({"Float": 3.5}));

    // A single undo reverts both settings (both nodes remain).
    assert_eq!(json_of(&call(&b, "undo", json!({})).await)["done"], true);
    let g = graph(&b).await;
    // Created nodes carry their default values: the undo goes back to them.
    let color = &g["nodes"][c.to_string()]["params"]["color"];
    assert!(color.is_null() || *color == json!({"Color": [0.0, 0.0, 0.0, 1.0]}), "{g}");
    let px = &g["nodes"][t.to_string()]["params"]["position_x"];
    assert!(px.is_null() || *px == json!({"Float": 0.0}), "{g}");
    assert_eq!(node_count(&g), 2);

    // A value of the wrong kind refuses the whole batch.
    let refused = call(
        &b,
        "set_params",
        json!({"settings": [
            {"node": c, "param": "color", "value": [1.0, 1.0, 1.0, 1.0]},
            {"node": t, "param": "position_x", "value": "text"}
        ]}),
    )
    .await;
    assert!(is_error(&refused));
    let color = graph(&b).await["nodes"][c.to_string()]["params"]["color"].clone();
    assert_ne!(color, json!({"Color": [1.0, 1.0, 1.0, 1.0]}), "nothing is applied");
    assert!(is_error(&call(&b, "set_params", json!({"settings": []})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn connect_and_disconnect_with_readable_shortcuts() {
    let b = bench(false).await;
    let j = json_of(
        &call(
            &b,
            "apply_commands",
            json!({"commands": [
                {"op": "add_node", "kind": "texture.color", "ref": "c"},
                {"op": "add_node", "kind": "output.screen", "ref": "s"}
            ]}),
        )
        .await,
    );
    let ids = batch_ids(&j);
    let (c, s) = (ids[0], ids[1]);
    let from = format!("{c}.output");
    let to = format!("{s}.input");
    let r = json_of(&call(&b, "connect", json!({"from": from, "to": to})).await);
    assert_eq!(r["applied"], true, "{r}");
    assert_eq!(graph(&b).await["links"].as_array().unwrap().len(), 1);
    // Notations refused: without a port, or with a non-numeric node.
    assert!(is_error(&call(&b, "connect", json!({"from": format!("{c}"), "to": to})).await));
    assert!(is_error(&call(&b, "connect", json!({"from": "c.output", "to": to})).await));
    let r = json_of(&call(&b, "disconnect", json!({"from": from, "to": to})).await);
    assert_eq!(r["applied"], true, "{r}");
    assert_eq!(graph(&b).await["links"].as_array().unwrap().len(), 0);
    // Undone by one undo: the link comes back.
    call(&b, "undo", json!({})).await;
    assert_eq!(graph(&b).await["links"].as_array().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn group_nodes_ungroup_and_expose_param() {
    let b = bench(false).await;
    let j = json_of(
        &call(&b, "apply_commands", json!({"commands": [{"op": "add_node", "kind": "texture.color", "ref": "c"}]})).await,
    );
    let c = batch_ids(&j)[0];

    let g1 = json_of(&call(&b, "group_nodes", json!({"nodes": [c], "name": "Fond"})).await);
    assert_eq!(g1["applied"], true, "{g1}");
    let comp = g1["component"].as_u64().expect("component id");
    let g = graph(&b).await;
    assert_eq!(g["nodes"][comp.to_string()]["kind"], "component");
    assert_eq!(g["nodes"][c.to_string()]["parent"], comp);

    let e = json_of(&call(&b, "expose_param", json!({"component": comp, "node": c, "param": "color", "name": "Teinte"})).await);
    assert_eq!(e["applied"], true, "{e}");
    let g = graph(&b).await;
    assert_eq!(g["nodes"][comp.to_string()]["exposed"]["Teinte"]["node"], c);
    assert_eq!(g["nodes"][comp.to_string()]["exposed"]["Teinte"]["param"], "color");

    let u = json_of(&call(&b, "ungroup", json!({"component": comp})).await);
    assert_eq!(u["applied"], true, "{u}");
    let g = graph(&b).await;
    assert!(g["nodes"].get(comp.to_string()).is_none(), "the component disappeared");
    assert!(g["nodes"][c.to_string()]["parent"].is_null());
    assert_eq!(node_count(&g), 1);

    // Ungroup is undone: the component comes back.
    call(&b, "undo", json!({})).await;
    assert_eq!(node_count(&graph(&b).await), 2);
    // An unknown component is refused.
    assert!(is_error(&call(&b, "ungroup", json!({"component": 999999})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn list_examples_and_open_example_read_the_examples_folder() {
    let folder = std::env::temp_dir().join(format!("projekt-mcp-examples-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(folder.join("sous")).unwrap();
    std::fs::write(folder.join("a.projekt"), Graph::new().to_json()).unwrap();
    std::fs::write(folder.join("sous").join("b.projekt"), Graph::new().to_json()).unwrap();
    std::fs::write(folder.join("notes.txt"), "not a project").unwrap();
    let racine = folder.clone();
    let b = bench_host(false, move |h| h.examples = Some(racine)).await;

    let l = json_of(&call(&b, "list_examples", json!({})).await);
    let names: Vec<&str> = l["examples"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(names, vec!["a.projekt", "sous/b.projekt"], "{l}");

    let opened = json_of(&call(&b, "open_example", json!({"name": "sous/b.projekt"})).await);
    assert_eq!(opened["opened"], true, "{opened}");
    assert_eq!(opened["example"], "sous/b.projekt");
    // Outside the folder, missing, or not a relative path: refused without opening anything.
    for name in ["../a.projekt", "absent.projekt", "/etc/passwd"] {
        assert!(is_error(&call(&b, "open_example", json!({"name": name})).await), "{name} must be refused");
    }
    let _ = std::fs::remove_dir_all(folder);
}

#[tokio::test(flavor = "multi_thread")]
async fn list_examples_without_folder_is_an_error() {
    let b = bench(false).await;
    assert!(is_error(&call(&b, "list_examples", json!({})).await));
    assert!(is_error(&call(&b, "open_example", json!({"name": "a.projekt"})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn snapshot_at_renders_at_an_instant_without_changing_the_graph() {
    let b = bench(false).await;
    let j = json_of(
        &call(
            &b,
            "apply_commands",
            json!({"commands": [
                {"op": "add_node", "kind": "texture.color", "ref": "c", "params": {"color": [1.0, 0.0, 0.0, 1.0]}},
                {"op": "add_node", "kind": "output.screen", "ref": "s"},
                {"op": "connect", "from": {"node": "c", "port": "output"}, "to": {"node": "s", "port": "input"}}
            ]}),
        )
        .await,
    );
    let c = batch_ids(&j)[0];
    // `time` and `position` together, or a negative time: refused.
    assert!(is_error(&call(&b, "snapshot_at", json!({"time": 1.0, "position": 4.0})).await));
    assert!(is_error(&call(&b, "snapshot_at", json!({"time": -1.0})).await));
    // Simulation options out of range or incomplete: refused.
    for bad in [
        json!({"bpm": 0}),
        json!({"warmup": -1}),
        json!({"warmup": 601}),
        json!({"link_slots": [{"slot": 0, "file": "a.wav"}]}),
        json!({"link_slots": [{"slot": 1}]}),
        json!({"link_slots": [{"slot": 1, "file": "a.wav", "values": {"level": 1}}]}),
        json!({"link_slots": [{"slot": 1, "values": {"volume": 1}}]}),
        json!({"link_slots": [{"slot": 1, "file": "a.wav"}, {"slot": 1, "file": "b.wav"}]}),
    ] {
        assert!(is_error(&call(&b, "snapshot_at", bad.clone()).await), "{bad}");
    }
    let before = graph(&b).await;
    if !b.gpu {
        assert!(is_error(&call(&b, "snapshot_at", json!({})).await));
        return;
    }
    for (args, borne) in [
        (json!({}), 64),
        (json!({"time": 2.5, "max_size": 16}), 16),
        (json!({"position": 8.0, "node": c, "max_size": 16}), 16),
        (json!({"position": 8.0, "bpm": 183, "warmup": 1, "max_size": 16,
                "link_slots": [{"slot": 5, "values": {"level": [[0, 0], [1, 1]]}}, {"slot": 1, "file": "kick.wav"}]}), 16),
    ] {
        let r = call(&b, "snapshot_at", args.clone()).await;
        assert!(!is_error(&r), "{args} : {r:?}");
        let ContentBlock::Image(img) = &r.content[0] else { panic!("image attendue : {:?}", r.content[0]) };
        use base64::Engine as _;
        let octets = base64::engine::general_purpose::STANDARD.decode(&img.data).unwrap();
        let png = image::load_from_memory(&octets).unwrap().to_rgba8();
        assert!(png.width().max(png.height()) <= borne, "{args}");
        assert_eq!(png.get_pixel(0, 0).0, [255, 0, 0, 255]);
    }
    assert_eq!(graph(&b).await, before, "the separate render does not change the graph");
}

#[tokio::test(flavor = "multi_thread")]
async fn transport_controls_the_audio_player() {
    let b = bench(false).await;
    // Without an audio player in the project: clear error.
    assert!(is_error(&call(&b, "transport", json!({"action": "pause"})).await));
    let j = json_of(
        &call(
            &b,
            "apply_commands",
            json!({"commands": [
                {"op": "add_node", "kind": "audio.player", "ref": "l"},
                {"op": "add_node", "kind": "texture.color", "ref": "c"}
            ]}),
        )
        .await,
    );
    let ids = batch_ids(&j);
    let (l, c) = (ids[0], ids[1]);
    // Without `node`, it is the first audio player of the project.
    let r = json_of(&call(&b, "transport", json!({"action": "pause"})).await);
    assert_eq!(r["node"], l, "{r}");
    assert_eq!(r["action"], "pause");
    let r = json_of(&call(&b, "transport", json!({"action": "seek", "position": 2.5, "node": l})).await);
    assert_eq!(r["action"], "seek");
    assert_eq!(r["position"], 2.5);
    assert_eq!(json_of(&call(&b, "transport", json!({"action": "play", "node": l})).await)["action"], "play");
    // Refused: seek without position, unknown action, negative position, node that is not a player.
    assert!(is_error(&call(&b, "transport", json!({"action": "seek"})).await));
    assert!(is_error(&call(&b, "transport", json!({"action": "advance"})).await));
    assert!(is_error(&call(&b, "transport", json!({"action": "seek", "position": -1.0})).await));
    assert!(is_error(&call(&b, "transport", json!({"action": "pause", "node": c})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn create_scene_3d_creates_the_scene_in_one_undoable_batch() {
    let b = bench(false).await;
    let r = json_of(
        &call(
            &b,
            "create_scene_3d",
            json!({
                "objects": [
                    {"shape": "sphere", "color": [1.0, 0.5, 0.2], "emission": 2.0},
                    {"shape": "cube", "position": [2.5, 0.0, 0.0], "roughness": 0.8}
                ],
                "camera": {"azimuth": 40.0, "distance": 6.0}
            }),
        )
        .await,
    );
    assert_eq!(r["applied"], true, "{r}");
    let (render, camera, light) = (r["render"].as_u64().unwrap(), r["camera"].as_u64().unwrap(), r["light"].as_u64().unwrap());
    assert!(r["output"].is_u64());
    let objects = r["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 2);
    for o in objects {
        assert!(o["shape"].is_u64() && o["transform"].is_u64() && o["material"].is_u64(), "{o}");
    }
    // Render, output, camera, light, then three nodes per object.
    assert_eq!(node_count(&graph(&b).await), 4 + 6);

    let d = json_of(&call(&b, "describe_node", json!({"node": render})).await);
    let input = |name: &str| d["inputs"].as_array().unwrap().iter().find(|p| p["name"] == name).cloned().unwrap();
    assert_eq!(input("object1")["connected"], format!("{}.output", objects[0]["material"]));
    assert_eq!(input("object2")["connected"], format!("{}.output", objects[1]["material"]));
    assert_eq!(input("camera")["connected"], format!("{camera}.output"));
    assert_eq!(input("light1")["connected"], format!("{light}.output"));

    let m = json_of(&call(&b, "describe_node", json!({"node": objects[0]["material"]})).await);
    let p = |id: &str| m["params"].as_array().unwrap().iter().find(|x| x["id"] == id).cloned().unwrap();
    assert_eq!(p("emission_intensity")["value"], 2.0);
    // f32 values: comparison within a tolerance.
    let color: Vec<f64> = p("color")["value"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    assert_eq!(color.len(), 4);
    for (got, expected) in color.iter().zip([1.0, 0.5, 0.2, 1.0]) {
        assert!((got - expected).abs() < 1e-6, "{color:?}");
    }

    // A single undo removes the whole scene.
    call(&b, "undo", json!({})).await;
    assert_eq!(node_count(&graph(&b).await), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn create_scene_3d_accepts_more_than_sixteen_objects() {
    let b = bench(false).await;
    let many: Vec<Value> = (0..40).map(|i| json!({"shape": "cube", "position": [i, 0, 0]})).collect();
    let r = json_of(&call(&b, "create_scene_3d", json!({"objects": many})).await);
    let objects = r["objects"].as_array().expect("objects");
    assert_eq!(objects.len(), 40, "{r}");
    let render = json_of(&call(&b, "describe_node", json!({"node": r["render"]})).await);
    let inputs = render["inputs"].as_array().unwrap();
    let input = |name: &str| inputs.iter().find(|e| e["name"] == name).unwrap_or_else(|| panic!("{name}: {render}"));
    assert_eq!(input("object40")["connected"], format!("{}.output", objects[39]["material"]));
    // One free input after the last linked one.
    assert!(input("object41")["connected"].is_null());
}

#[tokio::test(flavor = "multi_thread")]
async fn create_scene_3d_rejects_invalid_objects_without_creating_anything() {
    let b = bench(false).await;
    assert!(is_error(&call(&b, "create_scene_3d", json!({"objects": [{"shape": "pyramide"}]})).await));
    assert!(is_error(&call(&b, "create_scene_3d", json!({"objects": [{"shape": "sphere", "color": [1.0]}]})).await));
    assert_eq!(node_count(&graph(&b).await), 0);
    // Without light: no light node, and the 3D render receives none.
    let r = json_of(&call(&b, "create_scene_3d", json!({"objects": [], "light": false})).await);
    assert!(r["light"].is_null(), "{r}");
    assert_eq!(node_count(&graph(&b).await), 3, "render, output, camera");
}

#[tokio::test(flavor = "multi_thread")]
async fn set_preview_mode_sets_each_mode_and_the_pause() {
    let b = bench(false).await;
    let r = json_of(&call(&b, "set_preview_mode", json!({})).await);
    assert_eq!(r["mode"], "hover");
    assert_eq!(r["modes"], json!(["all", "output", "hover", "frozen"]));
    assert_eq!(r["pause"], false);

    for mode in ["all", "output", "hover", "frozen"] {
        let r = json_of(&call(&b, "set_preview_mode", json!({"mode": mode})).await);
        assert_eq!(r["mode"], mode);
        assert_eq!(r["pause"], false, "setting the mode does not touch the pause");
    }

    let r = json_of(&call(&b, "set_preview_mode", json!({"pause": true})).await);
    assert_eq!(r["pause"], true);
    assert_eq!(r["mode"], "frozen", "the pause alone leaves the mode unchanged");

    let r = json_of(&call(&b, "set_preview_mode", json!({"mode": "output"})).await);
    assert_eq!(r["mode"], "output");
    assert_eq!(r["pause"], true, "the mode alone leaves the pause unchanged");

    let r = json_of(&call(&b, "set_preview_mode", json!({"pause": false})).await);
    assert_eq!(r["pause"], false);

    // An unknown mode is refused, with the accepted values, and nothing changes.
    let e = call(&b, "set_preview_mode", json!({"mode": "bogus"})).await;
    assert!(is_error(&e));
    let ContentBlock::Text(t) = &e.content[0] else { panic!("text expected") };
    assert!(t.text.contains("unknown") && t.text.contains("bogus") && t.text.contains("hover"), "message: {}", t.text);
    let r = json_of(&call(&b, "set_preview_mode", json!({})).await);
    assert_eq!(r["mode"], "output");
    assert_eq!(r["pause"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn arrange_nodes_arranges_without_overlap_and_undoes_in_one_step() {
    let b = bench(false).await;
    // Three nodes at the same place (default position): the arrangement must separate them.
    call(
        &b,
        "apply_commands",
        json!({"commands": [
            {"op": "add_node", "kind": "texture.color", "ref": "c"},
            {"op": "add_node", "kind": "texture.color", "ref": "d"},
            {"op": "add_node", "kind": "output.screen", "ref": "s"},
            {"op": "connect", "from": {"node": "c", "port": "output"}, "to": {"node": "s", "port": "input"}}
        ]}),
    )
    .await;
    let before = graph(&b).await;
    let positions = |g: &Value| -> Vec<Value> { g["nodes"].as_object().unwrap().values().map(|n| n["position"].clone()).collect() };

    let r = json_of(&call(&b, "arrange_nodes", json!({})).await);
    assert_eq!(r["applied"], true);

    let after = graph(&b).await;
    assert_ne!(positions(&after), positions(&before), "the arrangement must move nodes");
    let g = projekt_graph::Graph::from_json(&after.to_string()).expect("graph relisible");

    // No node box overlaps another.
    let boxes: Vec<([f32; 2], [f32; 2])> = g
        .nodes()
        .map(|n| {
            let t = projekt_graph::arrange::estimated_size(&g, n.id);
            (n.position, [n.position[0] + t[0], n.position[1] + t[1]])
        })
        .collect();
    for (i, a) in boxes.iter().enumerate() {
        for other in &boxes[i + 1..] {
            let overlaps = a.0[0] < other.1[0] && other.0[0] < a.1[0] && a.0[1] < other.1[1] && other.0[1] < a.1[1];
            assert!(!overlaps, "overlapping nodes: {a:?} and {other:?}");
        }
    }

    // The flow goes from left to right: the output is to the right of all the sources.
    let x_output = g.nodes().find(|n| n.kind == "output.screen").unwrap().position[0];
    for n in g.nodes().filter(|n| n.kind == "texture.color") {
        assert!(n.position[0] < x_output, "source {:?} to the right of the output", n.position);
    }

    // A single undo reverts the whole arrangement: positions come back, nodes remain.
    let u = json_of(&call(&b, "undo", json!({})).await);
    assert_eq!(u["done"], true);
    let undone = graph(&b).await;
    assert_eq!(positions(&undone), positions(&before));
    assert_eq!(node_count(&undone), 3);

    // The second undo reverts the creation batch: the arrangement counted for a single step.
    call(&b, "undo", json!({})).await;
    assert_eq!(node_count(&graph(&b).await), 0);
}

/// `texture.subtitles` is listed by `describe_capabilities` with its parameters and its two outputs
/// (the Texture `output` and the Channels `events`), and can be created.
#[tokio::test(flavor = "multi_thread")]
async fn subtitles_node_is_described_and_creatable() {
    let b = bench(false).await;
    let r = json_of(&call(&b, "describe_capabilities", json!({})).await);
    let t = r["node_types"].as_array().unwrap().iter().find(|t| t["id"] == "texture.subtitles").expect("texture.subtitles is not listed");
    let text = t.to_string();
    for needle in ["file", "source", "offset", "max_duration", "pulse", "transform_case", "fade", "events", "output", "trigger"] {
        assert!(text.contains(&format!("\"{needle}\"")), "{needle} missing from {text}");
    }
    let r = call(&b, "apply_commands", json!({ "commands": [{"op": "add_node", "kind": "texture.subtitles", "ref": "s"}] })).await;
    assert!(r.is_error != Some(true), "{r:?}");
}

/// The `subtitles` tool lists the phrases of a `texture.subtitles`, retimes them (file rewritten
/// in the same format, `.bak` made once) and refuses a bad request without touching the file.
#[tokio::test(flavor = "multi_thread")]
async fn subtitles_tool_reads_and_retimes_the_phrases() {
    let dir = std::env::temp_dir().join(format!("projekt-mcp-subtitles-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("paroles.srt");
    let original = "1\n00:00:01,000 --> 00:00:02,000\nUn\n\n2\n00:00:03,000 --> 00:00:04,000\nDeux\n\n";
    std::fs::write(&file, original).unwrap();
    let b = bench(false).await;
    let r = call(&b, "apply_commands", json!({ "commands": [{"op": "add_node", "kind": "texture.subtitles", "ref": "s", "params": {"file": file.display().to_string()}}] })).await;
    assert!(r.is_error != Some(true), "{r:?}");
    let id = json_of(&r)["created_ids"][0]["id"].as_u64().unwrap();

    // Reading writes nothing.
    let r = json_of(&call(&b, "subtitles", json!({ "node": id })).await);
    assert_eq!(r["count"], 2);
    assert_eq!(r["cues"][1]["text"], "Deux");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
    assert!(!dir.join("paroles.srt.bak").exists());

    // Retiming: an edit and a global shift.
    let r = json_of(&call(&b, "subtitles", json!({ "node": id, "edits": [{"index": 0, "end": 2.5}], "shift": 0.5 })).await);
    assert_eq!(r["shift_applied"], 0.5);
    assert_eq!(r["warnings"], json!([]));
    assert_eq!(r["cues"][0]["start"], 1.5);
    assert_eq!(r["cues"][0]["end"], 3.0);
    assert_eq!(r["cues"][1]["start"], 3.5);
    assert_eq!(std::fs::read_to_string(dir.join("paroles.srt.bak")).unwrap(), original);
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.contains("00:00:01,500 --> 00:00:03,000") && written.contains("Deux"), "{written}");

    // A bad request is refused as a whole.
    for bad in [
        json!({ "node": id, "edits": [{"index": 9, "start": 1.0}] }),
        json!({ "node": id, "edits": [{"index": 0, "end": 0.1}] }),
        json!({ "node": id, "edits": [{"index": 1, "end": 9.0}, {"index": 0, "text": " "}] }),
    ] {
        let r = call(&b, "subtitles", bad).await;
        assert_eq!(r.is_error, Some(true), "{r:?}");
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), written);
    // Not a subtitles node.
    let r = call(&b, "apply_commands", json!({ "commands": [{"op": "add_node", "kind": "texture.text", "ref": "t"}] })).await;
    assert!(r.is_error != Some(true));
    let other = json_of(&r)["created_ids"][0]["id"].as_u64().unwrap();
    assert_eq!(call(&b, "subtitles", json!({ "node": other })).await.is_error, Some(true));
    std::fs::remove_dir_all(&dir).ok();
}

/// The 17 nodes of the P1 batch (from TouchDesigner): listed by `describe_capabilities`, and
/// each one can be created by `apply_commands` (ephemeral port, never 47810/47811).
const P1_NODES: [&str; 17] = [
    "texture.bloom", "texture.hsv", "texture.mirror", "texture.text", "texture.shape", "texture.switch",
    "texture.time_cache", "texture.corner_pin", "texture.to_channels", "channels.envelope", "channels.counter",
    "channels.logic", "channels.beat", "channels.midi_in", "channels.osc_in", "channels.osc_out", "geometry.deform",
];

#[tokio::test(flavor = "multi_thread")]
async fn p1_nodes_are_described_and_creatable() {
    let b = bench(false).await;
    let r = json_of(&call(&b, "describe_capabilities", json!({})).await);
    let types = r["node_types"].as_array().unwrap();
    for kind in P1_NODES {
        assert!(types.iter().any(|t| t["id"] == kind), "describe_capabilities does not list {kind}");
    }
    let commands: Vec<Value> = P1_NODES
        .iter()
        .enumerate()
        .map(|(i, kind)| json!({"op": "add_node", "kind": kind, "ref": format!("n{i}")}))
        .collect();
    let r = call(&b, "apply_commands", json!({ "commands": commands })).await;
    assert!(!is_error(&r), "{r:?}");
    let j = json_of(&r);
    assert_eq!(j["applied"], true);
    assert_eq!(j["created_ids"].as_array().unwrap().len(), P1_NODES.len());
    assert_eq!(node_count(&graph(&b).await), P1_NODES.len());
}

#[tokio::test]
async fn describe_node_of_an_audio_analysis_lists_the_sources_to_write_in_device() {
    let b = bench(false).await;
    let j = json_of(&call(&b, "apply_commands", json!({"commands": [{"op": "add_node", "kind": "audio.analysis", "ref": "a"}]})).await);
    let a = batch_ids(&j)[0];
    let d = json_of(&call(&b, "describe_node", json!({"node": a})).await);
    let devices: Vec<&str> = d["details"]["sources"].as_array().expect("sources").iter().map(|s| s["device"].as_str().unwrap()).collect();
    assert_eq!(devices, ["system output", "output: OUT 1-2 (BEHRINGER UMC 404HD 192k)", "IN 1-2 (BEHRINGER UMC 404HD 192k)"]);
    // The listed value is accepted as is by the `device` parameter.
    let set = call(&b, "set_params", json!({"settings": [{"node": a, "param": "device", "value": devices[2]}]})).await;
    assert!(!is_error(&set), "{set:?}");
    let d = json_of(&call(&b, "describe_node", json!({"node": a})).await);
    let value = d["params"].as_array().unwrap().iter().find(|p| p["id"] == "device").unwrap()["value"].clone();
    assert_eq!(value, devices[2]);
}

/// Node types added by the P2 batch (image, channels, 3D, camera, sharing, recording).
const P2_NODES: [&str; 31] = [
    "texture.tile", "texture.remap", "texture.channel_mix", "texture.math", "texture.luma_blur", "texture.convolve",
    "texture.optical_flow", "texture.ssao", "texture.camera",
    "channels.pattern", "channels.keyframes", "channels.to_texture", "channels.spring", "channels.delay", "channels.limit",
    "channels.switch", "channels.merge", "channels.fan", "channels.keyboard", "channels.mouse",
    "geometry.line", "geometry.circle", "geometry.sweep", "geometry.extrude", "geometry.text", "geometry.shader_material",
    "output.file", "output.ndi", "output.spout", "output.v4l2loopback",
    "texture.render3d",
];

#[tokio::test(flavor = "multi_thread")]
async fn describe_capabilities_lists_every_p2_node_and_apply_commands_creates_each() {
    let b = bench(false).await;
    let r = json_of(&call(&b, "describe_capabilities", json!({})).await);
    let types = r["node_types"].as_array().unwrap();
    for kind in P2_NODES {
        assert!(types.iter().any(|t| t["id"] == kind), "missing from describe_capabilities: {kind}");
    }
    let commands: Vec<Value> = P2_NODES
        .iter()
        .enumerate()
        .map(|(i, kind)| json!({"op": "add_node", "kind": kind, "ref": format!("n{i}"), "position": [i as f64 * 40.0, 0.0]}))
        .collect();
    let applied = call(&b, "apply_commands", json!({ "commands": commands })).await;
    assert!(!is_error(&applied), "{applied:?}");
    let j = json_of(&applied);
    assert_eq!(j["applied"], true);
    assert_eq!(j["created_ids"].as_array().unwrap().len(), P2_NODES.len());
    assert_eq!(node_count(&graph(&b).await), P2_NODES.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn panels_tool_adds_updates_removes_and_reports_orphans() {
    let b = bench(false).await;
    let r = json_of(&call(&b, "apply_commands", json!({"commands": [
        {"op": "add_node", "kind": "channels.counter", "ref": "c"}
    ]})).await);
    let node = r["created_ids"][0]["id"].as_u64().unwrap();
    assert!(json_of(&call(&b, "panels", json!({"action": "list"})).await)["panels"].as_array().unwrap().is_empty());

    let r = call(&b, "panels", json!({"action": "add_panel", "name": "Live", "columns": 4})).await;
    assert!(!is_error(&r), "{r:?}");
    let panel = json_of(&r)["panel"].as_u64().unwrap();
    let widget = json!({"kind": "knob", "label": "Mod", "cell": [0, 0], "span": [2, 2],
        "target": {"node": node, "param": "modulo"}});
    let r = json_of(&call(&b, "panels", json!({"action": "add_widget", "panel": "Live", "widget": widget})).await);
    assert_eq!(r["applied"], true);
    let wid = r["widget_id"].as_u64().unwrap();
    let listed = json_of(&call(&b, "panels", json!({"action": "list"})).await);
    assert_eq!(listed["panels"][0]["widgets"][0]["target_status"], "present");

    // Update replaces the widget.
    let pad = json!({"kind": "cue_go", "label": "GO", "cell": [2, 0], "midi": {"channel": 1, "kind": "note", "number": 36}});
    let r = call(&b, "panels", json!({"action": "update_widget", "panel": panel, "widget_id": wid, "widget": pad})).await;
    assert!(!is_error(&r), "{r:?}");
    let listed = json_of(&call(&b, "panels", json!({"action": "list"})).await);
    assert_eq!(listed["panels"][0]["widgets"][0]["kind"], "cue_go");

    // Invalid widgets are refused.
    let bad = json!({"kind": "fader", "cell": [3, 0], "span": [2, 1]});
    assert!(is_error(&call(&b, "panels", json!({"action": "add_widget", "panel": panel, "widget": bad})).await));
    let bad = json!({"kind": "slider", "cell": [0, 0]});
    assert!(is_error(&call(&b, "panels", json!({"action": "add_widget", "panel": panel, "widget": bad})).await));

    // A removed node leaves an orphan widget.
    let w2 = json!({"kind": "fader", "cell": [0, 1], "target": {"node": node, "param": "modulo"}});
    call(&b, "panels", json!({"action": "add_widget", "panel": panel, "widget": w2})).await;
    call(&b, "apply_commands", json!({"commands": [{"op": "remove_node", "node": node}]})).await;
    let listed = json_of(&call(&b, "panels", json!({"action": "list"})).await);
    assert_eq!(listed["panels"][0]["widgets"][1]["target_status"], "missing");

    let r = call(&b, "panels", json!({"action": "remove_widget", "panel": panel, "widget_id": wid})).await;
    assert!(!is_error(&r), "{r:?}");
    let r = call(&b, "panels", json!({"action": "remove_panel", "panel": "Live"})).await;
    assert!(!is_error(&r), "{r:?}");
    assert!(json_of(&call(&b, "panels", json!({"action": "list"})).await)["panels"].as_array().unwrap().is_empty());
    assert!(is_error(&call(&b, "panels", json!({"action": "remove_panel", "panel": 99})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn projectors_builds_the_chain_in_one_undoable_batch() {
    let b = bench(false).await;
    let src = json_of(&call(&b, "apply_commands", json!({"commands": [{"op": "add_node", "kind": "texture.color", "ref": "c"}]})).await);
    let source = src["created_ids"][0]["id"].as_u64().unwrap();
    let r = json_of(&call(&b, "projectors", json!({"source": source, "count": 2, "overlap": 0.2, "screens": [1, 2]})).await);
    assert_eq!(r["applied"], true, "{r}");
    let comp = r["component"].as_u64().unwrap();
    let chains = r["projectors"].as_array().unwrap();
    assert_eq!(chains.len(), 2);
    // Source, component, its input port, then four nodes per projector.
    let g = graph(&b).await;
    assert!(node_count(&g) >= 1 + 1 + 8, "{g}");

    let blend = json_of(&call(&b, "describe_node", json!({"node": chains[0]["edge_blend"]})).await);
    let p = |d: &Value, id: &str| d["params"].as_array().unwrap().iter().find(|x| x["id"] == id).cloned().unwrap()["value"].as_f64().unwrap();
    assert_eq!((p(&blend, "left"), p(&blend, "right")), (0.0, 0.2f32 as f64));
    let crop = json_of(&call(&b, "describe_node", json!({"node": chains[1]["crop"]})).await);
    assert!(p(&crop, "left") > 0.3 && p(&crop, "right") == 0.0);
    let out = json_of(&call(&b, "describe_node", json!({"node": chains[1]["output"]})).await);
    assert_eq!(p(&out, "screen"), 2.0);
    assert!(comp != source);

    // One undo removes everything.
    let u = json_of(&call(&b, "undo", json!({})).await);
    assert_eq!(u["done"], true, "{u}");
    assert_eq!(node_count(&graph(&b).await), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn projectors_refuses_bad_requests() {
    let b = bench(false).await;
    let r = call(&b, "projectors", json!({"source": 1, "count": 1})).await;
    assert_eq!(r.is_error, Some(true));
    let r = call(&b, "projectors", json!({"source": 1, "count": 3, "screens": [0]})).await;
    assert_eq!(r.is_error, Some(true));
    assert_eq!(node_count(&graph(&b).await), 0);
}
