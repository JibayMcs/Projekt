//! `--bench`: reproducible, windowless measurement of the evaluation cost of a project (see
//! `docs/dev/performance.md`).
//!
//! The load is that of the editor in a preview mode (`--preview-mode`, [`PreviewMode::All`] by
//! default: each frame evaluates all the nodes of the project), while a simulated Ableton
//! transport plays, with every node on screen and nothing selected, hovered or pinned (see
//! [`Editor`]). The project time advances by 1/60 s per frame, whatever the frames actually cost, so
//! two runs evaluate the same instants. The GPU work of a frame is finished before the next one
//! starts: frames never pile up and each GPU measurement belongs to its frame.
//!
//! Projekt Link slots not given by `--link-slot` send a constant analysis, so that the nodes that
//! listen to them run as during a session.
//!
//! Not measured: the editor interface itself and the reduction of its thumbnails.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use projekt_engine::{Engine, TimeStats, new_headless};
use projekt_graph::{Graph, NodeId};
use projekt_i18n::t;
use projekt_link::TransportSnapshot;
use projekt_audio::CHANNEL_NAMES;
use projekt_mcp::{LINK_SLOTS, LinkSlot, LinkSource, SimulationOptions};
use serde::Serialize;
use serde_json::{Value, json};

use crate::preview_modes::{self, FirstImages, PERIOD_PREVIEWS, PreviewMode, Situation};
use crate::simulation::{self, DEFAULT_BPM, LinkSimulation};

/// Frame rate of the simulated clock.
pub const BENCH_FPS: u32 = 60;
/// Number of measured frames when `--frames` is absent.
pub const DEFAULT_FRAMES: u32 = 300;
/// Seconds replayed before measuring when `--warmup` is absent: shaders compiled, files read,
/// stateful nodes settled.
pub const DEFAULT_WARMUP: f64 = 2.0;
/// Version of the JSON report: bumped when a field is renamed or removed.
pub const SCHEMA: u32 = 1;
/// Number of nodes listed in the JSON report, and on standard output.
const TOP_JSON: usize = 25;
const TOP_TEXT: usize = 15;
/// Value of every analysis channel of a slot that `--link-slot` does not describe.
const DEFAULT_SLOT_VALUE: f32 = 0.5;
/// Maximum wait for the media before the warmup.
const LOAD_TIMEOUT: Duration = Duration::from_secs(60);
/// Node types that send to the outside world and are not silent offline: never evaluated.
const NETWORK_KINDS: [&str; 1] = ["channels.osc_out"];

/// What `--bench` measures.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchOptions {
    pub project: PathBuf,
    /// Number of measured frames.
    pub frames: u32,
    /// Project resolution forced by `--size` (otherwise the one of the project).
    pub size: Option<(u32, u32)>,
    /// Where to write the JSON report.
    pub json: Option<PathBuf>,
    /// Position of the simulated transport at the first measured frame, in quarter notes.
    pub position: f64,
    /// Tempo, simulated Projekt Link slots and warmup.
    pub simulation: SimulationOptions,
    /// Preview mode of the editor whose load is measured (`--preview-mode`).
    pub preview_mode: PreviewMode,
}

/// Average, 95th percentile and maximum, in milliseconds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Distribution {
    pub avg: f64,
    pub p95: f64,
    pub max: f64,
}

impl Distribution {
    /// `None` without any sample. The percentile is the nearest rank.
    pub fn of(samples: &[Duration]) -> Option<Self> {
        let mut sorted = samples.to_vec();
        sorted.sort();
        let max = millis(*sorted.last()?);
        let rank = (sorted.len() * 95).div_ceil(100).max(1) - 1;
        let avg = millis(sorted.iter().sum::<Duration>()) / sorted.len() as f64;
        Some(Self { avg, p95: millis(sorted[rank]), max })
    }
}

fn millis(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

#[derive(Debug, Clone, Serialize)]
pub struct Adapter {
    pub name: String,
    pub backend: String,
    /// `discretegpu`, `integratedgpu`, `cpu` (software rendering)...
    pub device_type: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Cpu {
    /// Whole `Engine::evaluate` call of a frame.
    pub evaluation_ms: Distribution,
    /// Sum of the node times of a frame, as `get_performance` counts them. The rest of the
    /// evaluation (walking the graph, signatures, submission) belongs to no node.
    pub nodes_ms: Distribution,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Recomputed {
    pub avg: f64,
    pub min: usize,
    pub max: usize,
}

/// CPU cost of a node, with the definitions of the MCP tool `get_performance`.
#[derive(Debug, Clone, Serialize)]
pub struct NodeCost {
    pub node: u64,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// Average per measured frame (a frame that reuses the node counts as zero).
    pub avg_ms: f64,
    /// Longest recomputation.
    pub max_ms: f64,
    /// Number of measured frames that recomputed the node.
    pub recomputed: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct NodeError {
    pub node: u64,
    pub name: String,
    pub error: String,
}

/// The JSON report of `--bench`.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub schema: u32,
    pub version: String,
    /// File name of the project.
    pub project: String,
    pub adapter: Adapter,
    pub resolution: [u32; 2],
    pub fps: u32,
    pub frames: u32,
    pub warmup_frames: u32,
    pub bpm: f64,
    /// Transport position of the first measured frame, in quarter notes.
    pub position: f64,
    /// Preview mode measured (see [`BenchOptions::preview_mode`]).
    pub previews: &'static str,
    /// Nodes of the project, and those asked to the engine at the last frame (it adds their
    /// dependencies).
    pub nodes_total: usize,
    pub nodes_targeted: usize,
    pub cpu: Cpu,
    /// Wall time of a frame: evaluation, then wait for the GPU to finish.
    pub frame_ms: Distribution,
    /// `encoder`, `passes` (fallback) or `unavailable`.
    pub gpu_timing: &'static str,
    /// GPU time of the recomputed nodes of a frame; `null` if the device cannot measure it.
    pub gpu_frame_ms: Option<Distribution>,
    pub recomputed_per_frame: Recomputed,
    /// Most expensive nodes on the CPU, by decreasing average.
    pub nodes: Vec<NodeCost>,
    /// Nodes in error at the last frame: their cost is not representative.
    pub errors: Vec<NodeError>,
}

/// Arguments of `--bench` (after `--bench`).
pub fn parse(args: &[&str]) -> Result<BenchOptions, String> {
    let Some(project) = args.first().filter(|p| !p.starts_with('-')) else {
        return Err(t!("cli.bench.usage"));
    };
    let mut options = BenchOptions {
        project: project.into(),
        frames: DEFAULT_FRAMES,
        size: None,
        json: None,
        position: 0.0,
        simulation: SimulationOptions::default(),
        preview_mode: PreviewMode::All,
    };
    let mut it = args[1..].iter().copied();
    while let Some(option) = it.next() {
        match option {
            "--frames" => {
                options.frames = it.next().and_then(|v| v.parse().ok()).filter(|n| *n > 0).ok_or_else(|| t!("cli.bench.error.frames"))?;
            }
            "--size" => options.size = Some(it.next().and_then(size_parsed).ok_or_else(|| t!("cli.bench.error.size"))?),
            "--json" => options.json = Some(it.next().ok_or_else(|| t!("cli.bench.usage"))?.into()),
            "--position" => {
                options.position = it
                    .next()
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|v| v.is_finite() && *v >= 0.0)
                    .ok_or_else(|| t!("cli.bench.error.position"))?;
            }
            "--bpm" => options.simulation.bpm = Some(crate::cli::bpm_parsed(it.next())?),
            "--link-slot" => crate::cli::link_slot_parsed(it.next(), &mut options.simulation.link_slots)?,
            "--warmup" => options.simulation.warmup = Some(crate::cli::warmup_parsed(it.next())?),
            // `--previews` is the former name of the option.
            "--preview-mode" | "--previews" => {
                options.preview_mode = it.next().and_then(PreviewMode::from_name).ok_or_else(|| t!("cli.bench.error.preview_mode"))?;
            }
            other => return Err(t!("cli.error.unknown_option", option = other)),
        }
    }
    Ok(options)
}

/// `1280x720`.
fn size_parsed(value: &str) -> Option<(u32, u32)> {
    let (w, h) = value.split_once(['x', 'X'])?;
    let side = |v: &str| v.parse::<u32>().ok().filter(|n| (1..=16384).contains(n));
    Some((side(w)?, side(h)?))
}

/// The node selection of the editor, frame after frame: the same [`preview_modes::needs`] as the
/// application, with every node on screen and nothing selected, hovered or pinned, minus the
/// nodes that would send the frames outside (sharing outputs, recording, MIDI, OSC).
struct Editor {
    mode: PreviewMode,
    all: Vec<NodeId>,
    outputs: Vec<NodeId>,
    content: u64,
    first_images: FirstImages,
    /// Project time of the last update of the animated previews.
    previews_at: Option<f64>,
}

impl Editor {
    fn new(graph: &Graph, mode: PreviewMode) -> Self {
        let outputs = graph
            .nodes()
            .filter(|n| n.kind == "output.screen" || crate::share_input::SENDING_KINDS.contains(&n.kind.as_str()))
            .map(|n| n.id)
            .collect();
        Self {
            mode,
            all: graph.nodes().map(|n| n.id).collect(),
            outputs,
            content: preview_modes::content_key(graph),
            first_images: FirstImages::default(),
            previews_at: None,
        }
    }

    /// The nodes to evaluate at project time `time`.
    fn targets(&mut self, graph: &Graph, engine: &Engine, time: f64) -> Vec<NodeId> {
        let without_image = self.first_images.pending(graph, engine, &self.all, self.content, Instant::now());
        let needs = preview_modes::needs(&Situation {
            mode: self.mode,
            all: &self.all,
            outputs: &self.outputs,
            visible: &self.all,
            without_image: &without_image,
            selection: &[],
            hover: None,
            pinned: &BTreeSet::new(),
        });
        let mut targets = needs.continuous;
        // The tolerance keeps one frame in two at 60 fps, as the editor does.
        if self.previews_at.is_none_or(|at| time - at >= PERIOD_PREVIEWS.as_secs_f64() - 1e-3) {
            self.previews_at = Some(time);
            targets.extend(needs.animated);
        }
        // A node that sends outside is not run, what it reads is: the editor computes it.
        let kind = |id: NodeId| graph.node(id).map_or("", |n| n.kind.as_str());
        let silent = |id: NodeId| !crate::share_input::SENDING_KINDS.contains(&kind(id)) && !NETWORK_KINDS.contains(&kind(id));
        let upstream: Vec<NodeId> = targets
            .iter()
            .filter(|id| !silent(**id))
            .flat_map(|id| {
            let linked = graph.effective_input_ports(*id).into_values().map(|p| p.node);
            linked.chain(graph.node(*id).into_iter().flat_map(|n| {
                let cited = n.expressions.values().flat_map(|e| e.source_ids()).filter(|s| graph.node(*s).is_some());
                n.bindings.values().map(|b| b.source).chain(cited)
            }))
        })
        .collect();
        targets.extend(upstream);
        targets.into_iter().filter(|id| silent(*id)).collect()
    }
}

/// The simulated session: a playing transport dated on the engine's offline clock.
struct Session {
    link: LinkSimulation,
    bpm: f64,
    origin: Instant,
}

impl Session {
    fn set(&self, engine: &mut Engine, time: f64) {
        let beats = time * self.bpm / 60.0;
        let at = self.origin + Duration::from_secs_f64(time.max(0.0));
        let transport = TransportSnapshot { playing: true, bpm: self.bpm as f32, beats, num: 4, den: 4, received_at: Some(at) };
        engine.set_ableton(Some(self.link.snapshot(transport, time, at)));
    }
}

/// The slots of `--link-slot`, completed with a constant analysis on all the others.
fn link_slots(given: &[LinkSlot]) -> Vec<LinkSlot> {
    let constant = LinkSource::Values(CHANNEL_NAMES.iter().map(|name| (name.to_string(), vec![(0.0, DEFAULT_SLOT_VALUE)])).collect());
    let mut slots = given.to_vec();
    slots.extend(
        (1..=LINK_SLOTS).filter(|n| given.iter().all(|s| s.slot != *n)).map(|slot| LinkSlot { slot, source: constant.clone() }),
    );
    slots
}

/// Waits for the GPU to finish what was submitted.
fn wait_gpu(engine: &Engine) -> Result<(), String> {
    engine.device().poll(wgpu::PollType::wait_indefinitely()).map(|_| ()).map_err(|e| e.to_string())
}

/// Loads the media (first video frames, audio files) at `time`, without advancing it.
fn load_media(engine: &mut Engine, graph: &Graph, session: &Session, time: f64, editor: &mut Editor) -> Result<(), String> {
    let players = simulation::players(graph);
    let started = Instant::now();
    loop {
        session.set(engine, time);
        let targets = editor.targets(graph, engine, time);
        engine.evaluate(graph, time as f32, &targets).map_err(|e| e.to_string())?;
        wait_gpu(engine)?;
        let mut waiting = engine.awaiting_data();
        // A player the mode never computes loads nothing: it is not waited for.
        waiting.extend(
            players.iter().filter(|&&p| engine.evaluated(p) && engine.error(p).is_none() && simulation::player_duration(engine, p).is_none()),
        );
        if waiting.is_empty() {
            return Ok(());
        }
        if started.elapsed() >= LOAD_TIMEOUT {
            for node in waiting.iter().filter_map(|id| graph.node(*id)) {
                eprintln!("{}", t!("cli.bench.warning.waiting", name = node.name));
            }
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Runs the benchmark of `graph` (relative paths from `folder`).
pub fn run(graph: &Graph, folder: Option<&Path>, options: &BenchOptions) -> Result<Report, String> {
    let link = LinkSimulation::load(&link_slots(&options.simulation.link_slots), folder)?;
    let bpm = options.simulation.bpm.or_else(|| simulation::scene_tempo(graph)).unwrap_or(DEFAULT_BPM);
    let h = new_headless().map_err(|e| e.to_string())?;
    let adapter = Adapter {
        name: h.info.name.clone(),
        backend: format!("{:?}", h.info.backend).to_lowercase(),
        device_type: format!("{:?}", h.info.device_type).to_lowercase(),
    };
    let mut engine = Engine::new(h.device, h.queue);
    if let Some((w, height)) = options.size {
        engine.set_resolution(w, height);
    }
    engine.set_project_folder(folder);
    // Offline: the players follow the project time, nothing is recorded or sent to Live.
    engine.set_offline(true);
    let session = Session { link, bpm, origin: engine.offline_origin() };
    let mut editor = Editor::new(graph, options.preview_mode);

    let fps = f64::from(BENCH_FPS);
    let start = options.position * 60.0 / bpm;
    let warmup = (options.simulation.warmup.unwrap_or(DEFAULT_WARMUP) * fps).round() as u32;
    // The warmup ends where the measurement starts (before the song, if it starts at position 0).
    let first = start - f64::from(warmup) / fps;
    load_media(&mut engine, graph, &session, first, &mut editor)?;
    for k in 0..warmup {
        let time = first + f64::from(k) / fps;
        session.set(&mut engine, time);
        let targets = editor.targets(graph, &engine, time);
        engine.evaluate(graph, time as f32, &targets).map_err(|e| e.to_string())?;
        wait_gpu(&engine)?;
    }
    engine.collect_gpu();

    let frames = options.frames;
    let mut evaluation = Vec::with_capacity(frames as usize);
    let mut frame = Vec::with_capacity(frames as usize);
    let mut gpu = Vec::with_capacity(frames as usize);
    let mut in_nodes = Vec::with_capacity(frames as usize);
    let mut counts = Vec::with_capacity(frames as usize);
    // Sum, maximum and count of the recomputations of each node.
    let mut costs: BTreeMap<NodeId, TimeStats> = BTreeMap::new();
    let mut recomputations: BTreeMap<NodeId, usize> = BTreeMap::new();
    let mut targeted = 0;
    for k in 0..frames {
        let time = start + f64::from(k) / fps;
        session.set(&mut engine, time);
        let targets = editor.targets(graph, &engine, time);
        targeted = targets.len();
        let begun = Instant::now();
        let report = engine.evaluate(graph, time as f32, &targets).map_err(|e| e.to_string())?;
        evaluation.push(begun.elapsed());
        wait_gpu(&engine)?;
        frame.push(begun.elapsed());
        engine.collect_gpu();
        if report.recomputed.is_empty() {
            gpu.push(Duration::ZERO);
        } else if engine.gpu_frame_current() {
            gpu.extend(engine.gpu_frame());
        }
        counts.push(report.recomputed.len());
        let mut sum = Duration::ZERO;
        for id in report.recomputed {
            let duration = engine.compute_time(id).unwrap_or_default();
            sum += duration;
            // `avg` holds the sum until the report is built.
            let cost = costs.entry(id).or_default();
            cost.avg += duration;
            cost.max = cost.max.max(duration);
            *recomputations.entry(id).or_default() += 1;
        }
        in_nodes.push(sum);
    }

    let mut nodes: Vec<NodeCost> = costs
        .into_iter()
        .filter_map(|(id, cost)| {
            let n = graph.node(id)?;
            Some(NodeCost {
                node: id.0,
                name: n.name.clone(),
                kind: n.kind.clone(),
                avg_ms: millis(cost.avg) / f64::from(frames),
                max_ms: millis(cost.max),
                recomputed: recomputations.get(&id).copied().unwrap_or_default(),
            })
        })
        .collect();
    nodes.sort_by(|a, b| b.avg_ms.total_cmp(&a.avg_ms).then(a.node.cmp(&b.node)));
    nodes.truncate(TOP_JSON);

    let errors = graph
        .nodes()
        .filter_map(|n| Some(NodeError { node: n.id.0, name: n.name.clone(), error: engine.error(n.id)?.to_string() }))
        .collect();
    let resolution = engine.resolution();
    let gpu_timing = match (engine.gpu_timing_available(), engine.gpu_timing_uses_passes()) {
        (false, _) => "unavailable",
        (true, false) => "encoder",
        (true, true) => "passes",
    };
    Ok(Report {
        schema: SCHEMA,
        version: crate::version().to_string(),
        project: options.project.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        adapter,
        resolution: [resolution.0, resolution.1],
        fps: BENCH_FPS,
        frames,
        warmup_frames: warmup,
        bpm,
        position: options.position,
        previews: options.preview_mode.name(),
        nodes_total: graph.nodes().count(),
        nodes_targeted: targeted,
        cpu: Cpu {
            evaluation_ms: Distribution::of(&evaluation).unwrap_or_default(),
            nodes_ms: Distribution::of(&in_nodes).unwrap_or_default(),
        },
        frame_ms: Distribution::of(&frame).unwrap_or_default(),
        gpu_timing,
        gpu_frame_ms: engine.gpu_timing_available().then(|| Distribution::of(&gpu)).flatten(),
        recomputed_per_frame: Recomputed {
            avg: counts.iter().sum::<usize>() as f64 / f64::from(frames),
            min: counts.iter().copied().min().unwrap_or_default(),
            max: counts.iter().copied().max().unwrap_or_default(),
        },
        nodes,
        errors,
    })
}

/// Readable form of a report, for standard output.
pub fn text(r: &Report) -> String {
    let ms = |v: f64| format!("{v:.2}");
    let line = |d: &Distribution| t!("cli.bench.report.distribution", avg = ms(d.avg), p95 = ms(d.p95), max = ms(d.max));
    let mut out = vec![
        t!("cli.bench.report.title", project = r.project, version = r.version),
        t!("cli.bench.report.adapter", name = r.adapter.name, backend = r.adapter.backend, kind = r.adapter.device_type),
        t!(
            "cli.bench.report.setup",
            width = r.resolution[0],
            height = r.resolution[1],
            frames = r.frames,
            warmup = r.warmup_frames,
            bpm = r.bpm,
            position = format!("{:.1}", r.position),
            targeted = r.nodes_targeted,
            total = r.nodes_total
        ),
        String::new(),
        t!("cli.bench.report.cpu", times = line(&r.cpu.evaluation_ms)),
        t!("cli.bench.report.cpu_nodes", times = line(&r.cpu.nodes_ms)),
        match &r.gpu_frame_ms {
            Some(d) => t!("cli.bench.report.gpu", times = line(d)),
            None => t!("cli.bench.report.gpu_unavailable"),
        },
        t!("cli.bench.report.frame", times = line(&r.frame_ms)),
        t!(
            "cli.bench.report.recomputed",
            avg = format!("{:.1}", r.recomputed_per_frame.avg),
            min = r.recomputed_per_frame.min,
            max = r.recomputed_per_frame.max
        ),
        String::new(),
        t!("cli.bench.report.top"),
    ];
    for n in r.nodes.iter().take(TOP_TEXT) {
        out.push(t!(
            "cli.bench.report.node",
            avg = format!("{:8.3}", n.avg_ms),
            max = format!("{:8.3}", n.max_ms),
            count = format!("{:5}", n.recomputed),
            name = n.name,
            kind = n.kind,
            id = n.node
        ));
    }
    if !r.errors.is_empty() {
        out.push(String::new());
        out.extend(r.errors.iter().map(|e| t!("cli.bench.warning.node_error", name = e.name, error = e.error)));
    }
    out.join("\n")
}

/// `--bench` value that measures the synthetic scene, generated in a temporary folder.
pub const SYNTHETIC: &str = "synthetic";

/// The tiny boxes of `examples/bench`, embedded so that the scene can be written anywhere.
macro_rules! meshes {
    ($($n:literal),*) => {[$((
        concat!("mesh_", $n, ".glb"),
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/bench/mesh_", $n, ".glb")).as_slice(),
    )),*]};
}
const MESHES: [(&str, &[u8]); 14] = meshes!("01", "02", "03", "04", "05", "06", "07", "08", "09", "10", "11", "12", "13", "14");

const SCENE_TEMPO: f64 = 183.0;
const SCENE_TRANSFORMS: usize = 12;
const SCENE_CURVES: usize = 44;
/// Keys per curve: about 40 kB of parameters.
const SCENE_KEYS: usize = 900;
/// Length of the curves, in quarter notes.
const SCENE_SONG: f64 = 730.0;

/// Nodes and links of the synthetic scene, in the project file format.
#[derive(Default)]
struct SceneBuilder {
    nodes: serde_json::Map<String, Value>,
    links: Vec<Value>,
}

/// Binding of a parameter: source node, channel, scale and offset.
type Bound<'a> = (&'a str, usize, &'a str, f64, f64);

impl SceneBuilder {
    fn add(&mut self, kind: &str, name: String, (column, row): (usize, usize), params: Value, bindings: &[Bound<'_>]) -> usize {
        let id = self.nodes.len() + 1;
        let position = [column as f64 * 260.0, row as f64 * 180.0];
        let mut node = json!({ "id": id, "kind": kind, "name": name, "position": position, "params": params });
        if !bindings.is_empty() {
            node["bindings"] = bindings
                .iter()
                .map(|&(param, source, channel, scale, offset)| {
                    (param.to_string(), json!({ "source": source, "channel": channel, "scale": scale, "offset": offset }))
                })
                .collect::<serde_json::Map<_, _>>()
                .into();
        }
        self.nodes.insert(id.to_string(), node);
        id
    }

    fn link(&mut self, source: usize, target: usize, port: &str) {
        self.links.push(json!({ "from": { "node": source, "port": "output" }, "to": { "node": target, "port": port } }));
    }
}

/// A long curve that never rests, so that what it drives is recomputed at every frame.
fn curve_keys(index: usize) -> String {
    let keys: Vec<String> = (0..SCENE_KEYS)
        .map(|k| {
            let round = |v: f64, scale: f64| (v * scale).round() / scale;
            let (x, i) = (k as f64, index as f64);
            let t = round(x * SCENE_SONG / (SCENE_KEYS - 1) as f64, 1e3);
            let v = round(0.5 + 0.5 * (x * 0.7 + i).sin() * (x * 0.13 + i * 2.0).cos(), 1e4);
            let shape = if k % 16 == 0 { "bezier" } else { ["linear", "smooth", "linear", "constant"][k % 4] };
            format!(r#"{{"t":{t:?},"v":{v:?},"i":"{shape}"}}"#)
        })
        .collect();
    format!("[{}]", keys.join(","))
}

/// About 8 kB of WGSL, like the material of the real scene: the code is a parameter, and its size
/// weighs on every node signature.
fn material_code() -> String {
    const LAYERS: usize = 14;
    let helpers: String = (0..LAYERS)
        .map(|i| {
            let (columns, rows) = (4 + i, 3 + i);
            format!(
                r#"// Layer {i}: a grid of panels, each lit by the kick, shifted by the position in the song.
fn layer{i}(uv: vec2<f32>) -> vec3<f32> {{
    let cell = floor(uv * vec2<f32>({columns}.0, {rows}.0));
    let seed = fract(sin(dot(cell, vec2<f32>(127.1, 311.7)) + {i}.0) * 43758.5453);
    let inside = fract(uv * vec2<f32>({columns}.0, {rows}.0)) - vec2<f32>(0.5);
    let dot_size = 0.2 + 0.2 * fract(seed + p4 * 0.25);
    let lit = 1.0 - smoothstep(dot_size - 0.1, dot_size + 0.1, length(inside));
    return vec3<f32>(seed, 1.0 - seed, 0.5) * lit * (0.04 + 0.04 * p3);
}}
"#
            )
        })
        .collect();
    let total: String = (0..LAYERS).map(|i| format!("    c += layer{i}(s.uv);\n")).collect();
    format!(
        r#"{helpers}fn material(s: Surface) -> vec4<f32> {{
    var c = vec3<f32>(0.05, 0.06, 0.08) * (0.5 + p1);
{total}    emissive = c * p2 * 0.5;
    return vec4<f32>(c, 1.0);
}}
"#
    )
}

fn shader_code(index: usize) -> String {
    let (x, y) = (8 + index * 5, 6 + index * 3);
    format!(
        r#"fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {{
    let w = sin(uv.x * {x}.0 + t) * cos(uv.y * {y}.0 - t * 0.5);
    let c = vec3<f32>(0.5 + 0.5 * w, p1, 0.5 - 0.5 * w) * 0.35;
    return vec4<f32>(c, 1.0);
}}
"#
    )
}

/// The synthetic scene: the shape of a real music video, without its media. It refers to the
/// meshes by file name, next to the project.
fn scene_json() -> Value {
    let float = |v: f64| json!({ "Float": v });
    let int = |v: i32| json!({ "Int": v });
    let text = |v: String| json!({ "Text": v });
    let mut scene = SceneBuilder::default();

    // Session: the transport of Live and a few analysed tracks.
    let transport = scene.add("ableton.transport", t!("cli.bench.scene.transport"), (0, 0), json!({}), &[]);
    let analyses: Vec<usize> = (0..3)
        .map(|i| {
            let params = json!({ "source": int(2), "slot": int(i as i32 + 1) });
            scene.add("audio.analysis", t!("cli.bench.scene.analysis", n = i + 1), (0, i + 1), params, &[])
        })
        .collect();
    let smoothed: Vec<usize> = (0..2)
        .map(|i| {
            let params = json!({ "rise": float(0.04), "fall": float(0.4) });
            let node = scene.add("channels.smoothing", t!("cli.bench.scene.smoothing", n = i + 1), (1, i + 1), params, &[]);
            scene.link(analyses[i], node, "input");
            node
        })
        .collect();

    let curves: Vec<usize> = (0..SCENE_CURVES)
        .map(|i| {
            let params = json!({ "keys": text(curve_keys(i)), "source": int(1), "unit": int(1), "tempo": float(SCENE_TEMPO) });
            let name = t!("cli.bench.scene.curve", n = format!("{:02}", i + 1));
            scene.add("channels.keyframes", name, (2 + i / 11, i % 11), params, &[])
        })
        .collect();
    let mut curves = curves.into_iter();
    let mut curve = move || curves.next().expect("enough curves for the bindings");

    // Shader textures, shown by the materials.
    let shaders: Vec<usize> = (0..3)
        .map(|i| {
            let bound = [("p1", curve(), "value", 1.0, 0.0)];
            let name = t!("cli.bench.scene.screen", n = i + 1);
            scene.add("texture.shader", name, (6, i), json!({ "code": text(shader_code(i)) }), &bound)
        })
        .collect();

    let code = material_code();
    let mut objects = Vec::new();
    for (i, (file, _)) in MESHES.iter().enumerate() {
        let number = format!("{:02}", i + 1);
        let params = json!({ "file": text(file.to_string()) });
        let mesh = scene.add("geometry.import_gltf", t!("cli.bench.scene.mesh", n = number), (7, i), params, &[]);
        let mut last = mesh;
        if i < SCENE_TRANSFORMS {
            let (x, y) = (((i % 4) as f64 - 1.5) * 0.75, ((i / 4) as f64 - 1.0) * 0.55);
            let bound = [("position_y", curve(), "value", 0.15, y)];
            let name = t!("cli.bench.scene.placement", n = number);
            last = scene.add("geometry.transform", name, (8, i), json!({ "position_x": float(x) }), &bound);
            scene.link(mesh, last, "input");
        }
        let bound = [
            ("p1", curve(), "value", 1.0, 0.0),
            ("p2", smoothed[0], "level", 1.0, 0.3),
            ("p3", smoothed[1], "bass_attack", 1.0, 0.0),
            ("p4", transport, "beats", 1.0, 0.0),
        ];
        let params = json!({ "code": text(code.clone()), "roughness": float(0.55) });
        let name = t!("cli.bench.scene.material", n = number);
        let material = scene.add("geometry.shader_material", name, (9, i), params, &bound);
        scene.link(last, material, "geometry");
        scene.link(shaders[i % 3], material, "emission");
        objects.push(material);
    }

    let lights: Vec<usize> = (0..3)
        .map(|i| {
            let params = json!({ "type": int(0), "intensity": float(0.5 + 0.2 * i as f64) });
            scene.add("geometry.light", t!("cli.bench.scene.light", n = i + 1), (9, MESHES.len() + i), params, &[])
        })
        .collect();

    let camera = [
        ("azimuth", curve(), "value", 20.0, -10.0),
        ("elevation", curve(), "value", 10.0, 0.0),
        ("distance", curve(), "value", 0.5, 4.0),
        ("target_x", curve(), "value", 0.2, -0.1),
    ];
    let renders: Vec<usize> = [(t!("cli.bench.scene.render_all"), MESHES.len()), (t!("cli.bench.scene.render_one"), 1)]
        .into_iter()
        .enumerate()
        .map(|(i, (name, count))| {
            let params = json!({
                "fov": float(40.0), "msaa": int(1), "halo": float(0.25), "halo_radius": float(14.0),
                "default_lighting": { "Bool": false },
            });
            let render = scene.add("texture.render3d", name, (10, i * 3), params, &camera);
            for (k, object) in objects.iter().take(count).enumerate() {
                scene.link(*object, render, &format!("object{}", k + 1));
            }
            for (k, light) in lights.iter().enumerate() {
                scene.link(*light, render, &format!("light{}", k + 1));
            }
            render
        })
        .collect();

    let mut image = renders[0];
    for (i, top) in [renders[1], shaders[0], shaders[1]].into_iter().enumerate() {
        let bound = [("opacity", curve(), "value", 0.5, 0.1)];
        let name = t!("cli.bench.scene.composite", n = i + 1);
        let composite = scene.add("texture.composite", name, (11 + i, 0), json!({ "mode": int(1) }), &bound);
        scene.link(image, composite, "bottom");
        scene.link(top, composite, "top");
        image = composite;
    }
    let screen = scene.add("output.screen", t!("cli.bench.scene.output"), (14, 0), json!({}), &[]);
    scene.link(image, screen, "input");

    json!({
        "version": 2, "next_id": scene.nodes.len() + 1, "nodes": scene.nodes, "links": scene.links,
        "resolution": [1920, 1080],
    })
}

/// `projekt --bench-scene`: writes the synthetic scene to `output` and its meshes next to it.
/// Deterministic. A mesh file already there with another content is not overwritten.
pub fn write_scene(output: &Path) -> Result<(), String> {
    let write = |path: &Path, content: &[u8]| {
        std::fs::write(path, content).map_err(|e| t!("cli.error.write", path = path.display(), error = e))
    };
    let folder = folder_of(output);
    for (name, content) in MESHES {
        let path = folder.join(name);
        match std::fs::read(&path) {
            Ok(found) if found == content => {}
            Ok(_) => return Err(t!("cli.bench.scene.error.exists", path = path.display())),
            Err(_) => write(&path, content)?,
        }
    }
    write(output, format!("{}\n", scene_json()).as_bytes())
}

/// Folder of a file: an empty parent (bare file name) means the current folder.
fn folder_of(path: &Path) -> &Path {
    path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

/// A new folder of the system's temporary directory, removed when dropped.
struct TempFolder(PathBuf);

impl TempFolder {
    fn new() -> Result<Self, String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!("projekt-bench-{}-{stamp}-{n}", std::process::id()));
        // `create_dir` fails on an existing folder: nothing of someone else is written to or removed.
        std::fs::create_dir(&path).map_err(|e| t!("cli.error.write", path = path.display(), error = e))?;
        Ok(Self(path))
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `projekt --bench`: loads the project, measures it, prints the report and writes the JSON.
pub fn command(options: &BenchOptions) -> Result<(), String> {
    // The synthetic scene lives as long as the measurement.
    let temporary = if options.project == Path::new(SYNTHETIC) { Some(TempFolder::new()?) } else { None };
    let path = match &temporary {
        Some(folder) => {
            let path = folder.0.join("charge-clip.projekt");
            write_scene(&path)?;
            path
        }
        None => options.project.clone(),
    };
    let content = std::fs::read_to_string(&path).map_err(|e| t!("cli.error.read", path = path.display(), error = e))?;
    let graph = Graph::from_json(&content).map_err(|e| t!("cli.error.read_project", path = path.display(), error = e))?;
    let report = run(&graph, Some(folder_of(&path)), options)?;
    println!("{}", text(&report));
    if let Some(json) = &options.json {
        let content = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        std::fs::write(json, format!("{content}\n")).map_err(|e| t!("cli.error.write", path = json.display(), error = e))?;
        println!("{}", t!("cli.written", path = json.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_read_and_validated() {
        let options = parse(&["p.projekt"]).unwrap();
        assert_eq!((options.frames, options.size, options.json, options.position), (DEFAULT_FRAMES, None, None, 0.0));
        let options = parse(&["p.projekt", "--frames", "120", "--size", "640x360", "--json", "o.json", "--position", "64"]).unwrap();
        assert_eq!((options.frames, options.size, options.position), (120, Some((640, 360)), 64.0));
        assert_eq!(options.json, Some("o.json".into()));
        assert_eq!(options.preview_mode, PreviewMode::All);
        for mode in PreviewMode::ALL {
            assert_eq!(parse(&["p", "--preview-mode", mode.name()]).unwrap().preview_mode, mode);
        }
        assert_eq!(parse(&["p", "--previews", "output"]).unwrap().preview_mode, PreviewMode::Output);
        for bad in [
            &["p", "--preview-mode", "fast"][..],
            &["p", "--preview-mode"],
            &[][..],
            &["--frames", "3"],
            &["p", "--frames", "0"],
            &["p", "--frames"],
            &["p", "--size", "640"],
            &["p", "--size", "0x10"],
            &["p", "--json"],
            &["p", "--position", "-1"],
            &["p", "--bogus"],
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_distribution_uses_the_nearest_rank() {
        let samples: Vec<Duration> = (1..=100).rev().map(Duration::from_millis).collect();
        assert_eq!(Distribution::of(&samples), Some(Distribution { avg: 50.5, p95: 95.0, max: 100.0 }));
        let one = [Duration::from_millis(7)];
        assert_eq!(Distribution::of(&one), Some(Distribution { avg: 7.0, p95: 7.0, max: 7.0 }));
        assert_eq!(Distribution::of(&[]), None);
    }

    /// The synthetic scene keeps the shape of the music video it stands for.
    #[test]
    fn the_synthetic_scene_has_the_expected_shape() {
        let folder = TempFolder::new().unwrap();
        let path = folder.0.join("scene.projekt");
        write_scene(&path).unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        let graph = Graph::from_json(&content).unwrap();
        let count = |kind: &str| graph.nodes().filter(|n| n.kind == kind).count();
        for (kind, expected) in [
            ("geometry.import_gltf", 14),
            ("geometry.shader_material", 14),
            ("geometry.transform", 12),
            ("texture.render3d", 2),
            ("channels.keyframes", 44),
        ] {
            assert_eq!(count(kind), expected, "{kind}");
        }
        for n in graph.nodes().filter(|n| n.kind == "channels.keyframes") {
            let Some(projekt_graph::ParamValue::Text(keys)) = n.params.get("keys") else { panic!("{}: no keys", n.name) };
            assert!(keys.len() > 30_000, "{}: {} bytes of keys", n.name, keys.len());
        }
        for (name, mesh) in MESHES {
            assert_eq!(std::fs::read(folder.0.join(name)).unwrap(), mesh, "{name}");
        }
        // Deterministic.
        write_scene(&path).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
        // A different file under the name of a mesh is kept.
        std::fs::write(folder.0.join("mesh_01.glb"), b"mine").unwrap();
        assert!(write_scene(&path).is_err());
        assert_eq!(std::fs::read(folder.0.join("mesh_01.glb")).unwrap(), b"mine");
    }

    /// End to end: a few frames of the synthetic scene give a complete JSON report. No time budget.
    #[test]
    fn the_synthetic_scene_gives_a_complete_report() {
        let folder = TempFolder::new().unwrap();
        let scene = folder.0.join("scene.projekt");
        write_scene(&scene).unwrap();
        let json = folder.0.join("report.json");
        let (scene, report) = (scene.to_str().unwrap(), json.to_str().unwrap());
        let args = [scene, "--frames", "4", "--warmup", "0.1", "--size", "320x180", "--json", report];
        if let Err(e) = command(&parse(&args).unwrap()) {
            if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") {
                eprintln!("test skipped (PROJEKT_NO_GPU=1): {e}");
                return;
            }
            panic!("bench impossible ({e}); set PROJEKT_NO_GPU=1 to skip this test");
        }
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&json).unwrap()).unwrap();
        assert_eq!((v["schema"].as_u64(), v["frames"].as_u64()), (Some(u64::from(SCHEMA)), Some(4)));
        assert_eq!(v["resolution"], serde_json::json!([320, 180]));
        for key in ["version", "project", "gpu_timing"] {
            assert!(v[key].as_str().is_some_and(|s| !s.is_empty()), "{key}: {v}");
        }
        assert!(v["adapter"]["name"].is_string() && v["nodes_total"].as_u64() == v["nodes_targeted"].as_u64());
        let distribution = |d: &serde_json::Value| ["avg", "p95", "max"].iter().all(|k| d[k].as_f64().is_some_and(|x| x >= 0.0));
        assert!(distribution(&v["cpu"]["evaluation_ms"]) && distribution(&v["cpu"]["nodes_ms"]), "{v}");
        assert!(distribution(&v["frame_ms"]), "{v}");
        // The GPU time is absent only when the device cannot measure it.
        if v["gpu_timing"] == "unavailable" {
            assert!(v["gpu_frame_ms"].is_null());
        } else {
            assert!(distribution(&v["gpu_frame_ms"]), "{v}");
        }
        assert!(v["recomputed_per_frame"]["avg"].as_f64().is_some_and(|x| x > 0.0), "{v}");
        let nodes = v["nodes"].as_array().unwrap();
        assert!(!nodes.is_empty());
        for n in nodes {
            assert!(n["name"].is_string() && n["type"].is_string() && n["node"].is_u64(), "{n}");
            assert!(n["avg_ms"].is_f64() && n["max_ms"].is_f64() && n["recomputed"].as_u64().is_some_and(|c| c > 0), "{n}");
        }
        assert_eq!(v["errors"], serde_json::json!([]), "the synthetic scene renders without error");
    }
}
