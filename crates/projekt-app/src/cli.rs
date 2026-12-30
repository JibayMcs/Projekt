//! Command line: `--info`, `--snapshot <project> <png> [--snapshot-position <quarter notes>]
//! [--bpm <tempo>] [--link-slot <slot>=<stem or JSON>]... [--warmup <s>]`,
//! `--catalog-json [file]` (node catalog, no window or GPU), `--export <project> <output> ...`
//! (offline video export, see `crate::export`), `--codecs`, `--bench <project> ...` (performance
//! measurement, see `crate::bench`), `--depth <input> --output <output>` (depth of a video or a
//! picture, see `crate::depth`), `--bench-scene <output>` (writes its synthetic scene),
//! otherwise the interface.
//! `--no-mcp` (or PROJEKT_MCP=0) prevents the built-in MCP server from starting.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use projekt_engine::{Engine, LinkSnapshot, new_headless};
use projekt_graph::{Graph, NodeId};
use projekt_mcp::{BPM_RANGE, Instant as SnapshotInstant, LINK_SLOTS, LinkSlot, LinkSource, MAX_WARMUP, SimulationOptions, parse_values};
use projekt_link::TransportSnapshot;

use projekt_i18n::t;

use crate::gpu;
use crate::simulation::{self, DEFAULT_BPM, DEFAULT_WARMUP, LinkSimulation};

#[derive(Debug, PartialEq)]
pub enum Command {
    Interface { project: Option<PathBuf>, without_mcp: bool, without_update: bool },
    Info,
    /// `position`: simulated Ableton transport position, in quarter notes (absent: no Ableton state).
    Snapshot { project: PathBuf, png: PathBuf, position: Option<f64>, options: SimulationOptions },
    /// Node type catalog as JSON: on standard output if `file` is absent.
    Catalog { file: Option<PathBuf> },
    /// Deterministic offline video export (`--export`, see `crate::export`).
    Export { project: PathBuf, job: crate::export::ExportJob },
    /// Depth of a video or a picture (`--depth`, see `crate::depth`).
    Depth(crate::depth::CommandLine),
    /// Windowless performance measurement (`--bench`, see `crate::bench`).
    Bench(crate::bench::BenchOptions),
    /// Writes the synthetic scene of the benchmark (`--bench-scene`).
    BenchScene { output: PathBuf },
    /// Video encoders available on this machine (`--codecs`).
    Codecs,
    Help,
    Version,
}

pub fn parse_args(args: &[String]) -> Result<Command, String> {
    // `--no-mcp` applies to the interface, wherever it is placed on the line.
    let without_mcp = args.iter().any(|a| a == "--no-mcp");
    // Same for `--no-update`: no check for a new version at startup.
    let without_update = args.iter().any(|a| a == "--no-update");
    let args: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--no-mcp" && *a != "--no-update")
        .collect();
    let mut it = args.into_iter();
    match it.next() {
        None => Ok(Command::Interface { project: None, without_mcp, without_update }),
        Some("--info") => Ok(Command::Info),
        Some("--catalog-json") => {
            let file = match it.next() {
                None => None,
                Some(f) if !f.starts_with('-') => Some(PathBuf::from(f)),
                Some(other) => return Err(t!("cli.error.unknown_option", option = other)),
            };
            match it.next() {
                None => Ok(Command::Catalog { file }),
                Some(_) => Err(usage_catalog()),
            }
        }
        Some("--export") => {
            let rest: Vec<&str> = it.collect();
            let (project, job) = crate::export::parse(&rest)?;
            Ok(Command::Export { project, job })
        }
        Some("--depth") => {
            let rest: Vec<&str> = it.collect();
            Ok(Command::Depth(crate::depth::parse(&rest)?))
        }
        Some("--bench") => {
            let rest: Vec<&str> = it.collect();
            Ok(Command::Bench(crate::bench::parse(&rest)?))
        }
        Some("--bench-scene") => match (it.next(), it.next()) {
            (Some(output), None) if !output.starts_with('-') => Ok(Command::BenchScene { output: output.into() }),
            _ => Err(t!("cli.bench.scene.usage")),
        },
        Some("--codecs") => Ok(Command::Codecs),
        Some("--help" | "-h") => Ok(Command::Help),
        Some("--version" | "-V") => Ok(Command::Version),
        Some("--snapshot") => {
            let (Some(p), Some(o)) = (it.next(), it.next()) else {
                return Err(usage_snapshot());
            };
            let mut position = None;
            let mut options = SimulationOptions::default();
            while let Some(option) = it.next() {
                match option {
                    "--snapshot-position" => position = Some(position_parsed(it.next())?),
                    "--bpm" => options.bpm = Some(bpm_parsed(it.next())?),
                    "--link-slot" => link_slot_parsed(it.next(), &mut options.link_slots)?,
                    "--warmup" => options.warmup = Some(warmup_parsed(it.next())?),
                    other => return Err(t!("cli.error.unknown_option", option = other)),
                }
            }
            Ok(Command::Snapshot { project: p.into(), png: o.into(), position, options })
        }
        Some(o) if o.starts_with('-') => Err(t!("cli.error.unknown_option", option = o)),
        Some(path) => Ok(Command::Interface { project: Some(path.into()), without_mcp, without_update }),
    }
}

fn usage_catalog() -> String {
    t!("cli.usage.catalog")
}

fn usage_snapshot() -> String {
    t!("cli.usage.snapshot")
}

/// Position given to `--snapshot-position`: a finite, non-negative number of quarter notes.
fn position_parsed(value: Option<&str>) -> Result<f64, String> {
    let error = || t!("cli.error.snapshot_position");
    let v: f64 = value.ok_or_else(error)?.parse().map_err(|_| error())?;
    if v.is_finite() && v >= 0.0 { Ok(v) } else { Err(error()) }
}

/// Value of `--bpm`.
pub(crate) fn bpm_parsed(value: Option<&str>) -> Result<f64, String> {
    value.and_then(|v| v.parse::<f64>().ok()).filter(|v| BPM_RANGE.contains(v)).ok_or_else(|| t!("cli.error.bpm"))
}

/// Value of `--warmup`, in seconds.
pub(crate) fn warmup_parsed(value: Option<&str>) -> Result<f64, String> {
    value
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| (0.0..=MAX_WARMUP).contains(v))
        .ok_or_else(|| t!("cli.error.warmup"))
}

/// Value of `--link-slot`: `<slot>=<audio or .json file>` or `<slot>={JSON values}`.
pub(crate) fn link_slot_parsed(value: Option<&str>, slots: &mut Vec<LinkSlot>) -> Result<(), String> {
    let error = || t!("cli.error.link_slot", value = value.unwrap_or_default());
    let (slot, source) = value.and_then(|v| v.split_once('=')).ok_or_else(error)?;
    let slot = slot.trim().parse::<u8>().ok().filter(|s| (1..=LINK_SLOTS).contains(s)).ok_or_else(error)?;
    if source.trim().is_empty() || slots.iter().any(|s| s.slot == slot) {
        return Err(error());
    }
    let source = if source.trim_start().starts_with('{') {
        let json = serde_json::from_str(source).map_err(|_| error())?;
        parse_values(&json).map_err(|_| error())?
    } else {
        LinkSource::File(source.into())
    };
    slots.push(LinkSlot { slot, source });
    Ok(())
}

fn help_text() -> String {
    format!("{}\n{}\n{}\n{}", t!("cli.help"), t!("export.cli.help"), t!("depth.cli.help"), t!("cli.bench.help"))
}

/// Runs the command and returns the process exit code.
pub fn launch(args: Vec<String>) -> i32 {
    let cmd = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    // For the depth nodes of every engine (interface, export, snapshot).
    crate::depth::register_provider();
    let r = match cmd {
        Command::Help => {
            println!("{}", help_text());
            Ok(())
        }
        Command::Version => {
            println!("{}", t!("cli.version", version = crate::version()));
            Ok(())
        }
        Command::Info => info(),
        Command::Snapshot { project, png, position, options } => snapshot(&project, &png, position, &options),
        Command::Catalog { file } => catalog(file.as_deref()),
        Command::Export { project, job } => {
            crate::journal::init();
            crate::export::command(&project, &job)
        }
        Command::Depth(line) => {
            crate::journal::init();
            crate::depth::command(&line)
        }
        Command::Bench(options) => crate::bench::command(&options),
        Command::BenchScene { output } => {
            crate::bench::write_scene(&output).map(|()| println!("{}", t!("cli.written", path = output.display())))
        }
        Command::Codecs => {
            crate::export::codecs();
            Ok(())
        }
        Command::Interface { project, without_mcp, without_update } => {
            crate::journal::init();
            let mcp_env = std::env::var(crate::mcp::VARIABLE_ACTIVATION).ok();
            let update_env = std::env::var(crate::update::VARIABLE_ACTIVATION).ok();
            let without_update_check = without_update || update_env.as_deref().map(str::trim) == Some("0");
            crate::app::launch(project, crate::mcp::request_active(without_mcp, mcp_env.as_deref()), without_update_check)
        }
    };
    projekt_engine::depth_model::close_retired(Duration::from_secs(5));
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{}", t!("cli.error.prefix", error = e));
            1
        }
    }
}

fn info() -> Result<(), String> {
    let h = new_headless().map_err(|e| e.to_string())?;
    println!("{}", gpu::description(&h.info));
    Ok(())
}

/// Writes the node type catalog (same source as the MCP tool `describe_capabilities`).
/// Creates neither a window nor a GPU engine: the registry is enough.
fn catalog(file: Option<&Path>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&projekt_mcp::catalog_json(crate::version(), crate::catalog::description))
        .map_err(|e| t!("cli.error.catalog", error = e))?;
    match file {
        None => println!("{text}"),
        Some(path) => {
            std::fs::write(path, format!("{text}\n")).map_err(|e| t!("cli.error.write", path = path.display(), error = e))?;
            println!("{}", t!("cli.written", path = path.display()));
        }
    }
    Ok(())
}

/// Number of frames evaluated before reading the result of a `--snapshot`: stateful nodes
/// (feedback) thus have time to settle. The last frame is at the requested instant.
pub const SNAPSHOT_FRAMES: u32 = 30;

/// Renders the project's first `output.screen` node, without a window, at instant `time`, after
/// [`SNAPSHOT_FRAMES`] frames (at 30 frames per second, the last one at `time`).
pub fn render(graph: &Graph, time: f32) -> Result<image::RgbaImage, String> {
    render_from(graph, time, None)
}

/// Like [`render`], with the project file's folder (base of the relative paths of the
/// image and video nodes).
pub fn render_from(graph: &Graph, time: f32, folder: Option<&Path>) -> Result<image::RgbaImage, String> {
    render_images_from(graph, time, SNAPSHOT_FRAMES, folder)
}

/// Like [`render`], with `images` frames evaluated (at least one) at 30 per second.
pub fn render_images(graph: &Graph, time: f32, images: u32) -> Result<image::RgbaImage, String> {
    render_images_from(graph, time, images, None)
}

/// Like [`render_images`], with the project file's folder.
pub fn render_images_from(graph: &Graph, time: f32, images: u32, folder: Option<&Path>) -> Result<image::RgbaImage, String> {
    let frames = Frames { time, before: images.max(1) - 1, replay: false, wait_each: false, transport: None };
    render_with(graph, None, folder, &frames)
}

/// Like [`render`], with the Ableton transport stopped at `position` (in quarter notes):
/// the `ableton.*` nodes read this simulated state, as during a Live session.
///
/// The project time is the position converted to seconds at the tempo of the scene (see
/// [`simulation::scene_tempo`], 120 by default): video nodes in locked mode thus seek the same
/// position as the transport.
pub fn render_at_position(graph: &Graph, position: f64, folder: Option<&Path>) -> Result<image::RgbaImage, String> {
    render_framing(graph, None, SnapshotInstant::Position(position), folder, &SimulationOptions::default(), None)
}

/// Renders `node` (or the project output if `None`) at instant `moment`, like `--snapshot`, in a
/// separate engine: the visible state (temporal nodes, feedback, transport) is untouched.
///
/// - A position, a tempo or simulated slots give an Ableton state whose transport is stopped at
///   the instant; a position gives the project time at that tempo.
/// - `live_bpm` (tempo received from Live) is used when neither `options` nor the scene has one.
/// - A warmup (asked, or [`DEFAULT_WARMUP`] for a scene with stateful nodes) evaluates every frame
///   from that many seconds before the instant, at 30 per second, with the transport advancing and
///   the `audio.player` nodes placed accordingly: particles, feedback, smoothing and springs have
///   the state they would have. The cost is one evaluation of the scene per simulated frame.
/// - A warmup of 0 asked explicitly is the render of 0.8.1: [`SNAPSHOT_FRAMES`] frames, no replay,
///   and the tempo of `options` or [`DEFAULT_BPM`] (see [`plan`]).
pub fn render_framing(
    graph: &Graph,
    node: Option<NodeId>,
    moment: SnapshotInstant,
    folder: Option<&Path>,
    options: &SimulationOptions,
    live_bpm: Option<f64>,
) -> Result<image::RgbaImage, String> {
    let Plan { bpm, time, position, before, replay, wait_each } = plan(graph, moment, options, live_bpm);
    let transport = match position {
        Some(position) => {
            let link = LinkSimulation::load(&options.link_slots, folder)?;
            Some(Transport { link, position, bpm, origin: Instant::now() })
        }
        None => None,
    };
    render_with(graph, node, folder, &Frames { time, before, replay, wait_each, transport })
}

/// What [`render_framing`] decides from its options, before touching the GPU.
#[derive(Debug, PartialEq)]
struct Plan {
    bpm: f64,
    /// Project time of the rendered frame.
    time: f32,
    /// Position of the simulated transport, if there is one.
    position: Option<f64>,
    /// See [`Frames`] for the last three.
    before: u32,
    replay: bool,
    wait_each: bool,
}

fn plan(graph: &Graph, moment: SnapshotInstant, options: &SimulationOptions, live_bpm: Option<f64>) -> Plan {
    // `warmup` 0 asks for the render of 0.8.1, which knew neither the replay nor the tempo of the
    // scene or of Live.
    let historical = options.warmup == Some(0.0);
    let scene_bpm = || simulation::scene_tempo(graph).or(live_bpm).filter(|_| !historical);
    let bpm = options.bpm.or_else(scene_bpm).unwrap_or(DEFAULT_BPM);
    let (time, position) = match moment {
        SnapshotInstant::Time(t) => {
            let simulated = options.bpm.is_some() || !options.link_slots.is_empty();
            (t, simulated.then(|| f64::from(t) * bpm / 60.0))
        }
        SnapshotInstant::Position(p) => ((p * 60.0 / bpm) as f32, Some(p)),
    };
    let stateful = simulation::has_state(graph);
    // Without any option on a stateless scene, the render is the plain one: a few frames to let
    // the media load, the transport and the players untouched.
    let replay = !historical && (stateful || *options != SimulationOptions::default());
    let warmup = options.warmup.or(stateful.then_some(DEFAULT_WARMUP)).filter(|_| !historical);
    let before = warmup.map_or(SNAPSHOT_FRAMES - 1, |w| (w.clamp(0.0, MAX_WARMUP) * f64::from(SNAPSHOT_FPS)).round() as u32);
    Plan { bpm, time, position, before, replay, wait_each: replay && stateful }
}

/// Frame rate of the frames evaluated before a snapshot.
pub const SNAPSHOT_FPS: u32 = 30;

/// Maximum wait for a video's first frame before a `--snapshot`.
pub const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(10);

/// Maximum wait for the audio files of the players to be decoded.
const AUDIO_TIMEOUT: Duration = Duration::from_secs(30);

/// Simulated Ableton state of a snapshot: no notes, and a stopped transport, hence no
/// extrapolation. A render at a given position is thus deterministic.
struct Transport {
    link: LinkSimulation,
    /// Position (quarter notes) at the rendered instant.
    position: f64,
    bpm: f64,
    origin: Instant,
}

impl Transport {
    /// State `ago` seconds before the rendered instant.
    fn state(&self, ago: f64) -> LinkSnapshot {
        let beats = self.position - ago * self.bpm / 60.0;
        let transport = TransportSnapshot { playing: false, bpm: self.bpm as f32, beats, num: 4, den: 4, received_at: None };
        self.link.snapshot(transport, beats * 60.0 / self.bpm, self.origin)
    }
}

/// Which frames a snapshot evaluates.
struct Frames {
    /// Project time of the rendered frame.
    time: f32,
    /// Number of frames evaluated before it.
    before: u32,
    /// The frames are a replay: offline engine, players placed, transport advancing.
    replay: bool,
    /// Wait for the media (video seek) at every frame, not only at the last one.
    wait_each: bool,
    transport: Option<Transport>,
}

fn render_with(graph: &Graph, node: Option<NodeId>, folder: Option<&Path>, frames: &Frames) -> Result<image::RgbaImage, String> {
    let output = match node {
        Some(n) if graph.node(n).is_some() => n,
        Some(n) => return Err(t!("cli.error.node_not_found", id = n.0)),
        None => {
            graph
                .nodes()
                .find(|n| n.kind == "output.screen")
                .ok_or_else(|| t!("cli.error.no_output_node"))?
                .id
        }
    };
    let h = new_headless().map_err(|e| e.to_string())?;
    let mut engine = Engine::new(h.device, h.queue);
    engine.set_project_folder(folder);
    engine.set_offline(frames.replay);
    // Every frame of a snapshot is computed in order, as an offline render would.
    engine.set_synchronous(true);
    let time = frames.time;
    let at = |k: u32| time - k as f32 / SNAPSHOT_FPS as f32;
    let ableton = |k: u32| {
        let ago = if frames.replay { f64::from(k) / f64::from(SNAPSHOT_FPS) } else { 0.0 };
        frames.transport.as_ref().map(|t| t.state(ago))
    };
    let mut targets = vec![output];
    if frames.replay {
        // Every player runs from the first frame, even one only reached later (switch).
        let players = simulation::players(graph);
        let start = at(frames.before);
        let started = Instant::now();
        while !players.is_empty() {
            engine.set_ableton(ableton(frames.before));
            engine.evaluate(graph, start, &players).map_err(|e| e.to_string())?;
            let loading =
                players.iter().any(|&p| engine.error(p).is_none() && simulation::player_duration(&engine, p).is_none());
            if !loading || started.elapsed() >= AUDIO_TIMEOUT {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let beats = frames.transport.as_ref().map(|t| t.position);
        simulation::seek_players(&mut engine, graph, &players, beats, f64::from(time), f64::from(start.max(0.0)));
        targets.extend(players);
    }
    let mut wait_each = frames.wait_each;
    for k in (0..=frames.before).rev() {
        let t = at(k);
        engine.set_ableton(ableton(k));
        engine.evaluate(graph, t, &targets).map_err(|e| e.to_string())?;
        let waited = Instant::now();
        while wait_each && !engine.awaiting_data().is_empty() {
            if waited.elapsed() >= FIRST_FRAME_TIMEOUT {
                // A media that never comes must not cost the timeout at every frame.
                wait_each = false;
            }
            std::thread::sleep(Duration::from_millis(2));
            engine.evaluate(graph, t, &targets).map_err(|e| e.to_string())?;
        }
    }
    // A video decodes on its own thread: until its first frame has arrived, the render would
    // be black. Re-evaluate at the same instant until it is ready, with a maximum timeout.
    let started = Instant::now();
    loop {
        let waiting: Vec<String> = engine
            .awaiting_data()
            .into_iter()
            .filter_map(|id| graph.nodes().find(|n| n.id == id).map(|n| n.name.clone()))
            .collect();
        if waiting.is_empty() {
            break;
        }
        if started.elapsed() >= FIRST_FRAME_TIMEOUT {
            for name in &waiting {
                eprintln!(
                    "warning: node \u{ab} {name} \u{bb}: first frame not decoded after {} s, the render may be black",
                    FIRST_FRAME_TIMEOUT.as_secs()
                );
            }
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        engine.evaluate(graph, time, &[output]).map_err(|e| e.to_string())?;
    }
    // A node in error (missing video file, closed audio input...) does not block the render:
    // the engine keeps its last frame (or a transparent one) and the node is still reported
    // on stderr, like on its panel. A project can thus render with a fallback.
    for n in graph.nodes() {
        if let Some(e) = engine.error(n.id) {
            eprintln!("warning: node \u{ab} {} \u{bb} in error: {e}", n.name);
        }
    }
    engine.read_rgba8(output).map_err(|e| e.to_string())
}

fn snapshot(project: &Path, png: &Path, position: Option<f64>, options: &SimulationOptions) -> Result<(), String> {
    let text = std::fs::read_to_string(project).map_err(|e| t!("cli.error.read", path = project.display(), error = e))?;
    let graph = Graph::from_json(&text).map_err(|e| t!("cli.error.read_project", path = project.display(), error = e))?;
    let moment = position.map_or(SnapshotInstant::Time(1.0), SnapshotInstant::Position);
    let img = render_framing(&graph, None, moment, project.parent(), options, None)?;
    img.save(png).map_err(|e| t!("cli.error.write", path = png.display(), error = e))?;
    println!("{}", t!("cli.written_size", path = png.display(), width = img.width(), height = img.height()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn options_are_parsed() {
        assert_eq!(parse_args(&a(&[])), Ok(Command::Interface { project: None, without_mcp: false, without_update: false }));
        assert_eq!(parse_args(&a(&["--no-mcp"])), Ok(Command::Interface { project: None, without_mcp: true, without_update: false }));
        assert_eq!(
            parse_args(&a(&["--no-mcp", "x.projekt"])),
            Ok(Command::Interface { project: Some("x.projekt".into()), without_mcp: true, without_update: false })
        );
        assert_eq!(
            parse_args(&a(&["x.projekt", "--no-update"])),
            Ok(Command::Interface { project: Some("x.projekt".into()), without_mcp: false, without_update: true })
        );
        assert_eq!(parse_args(&a(&["--version"])), Ok(Command::Version));
        assert_eq!(parse_args(&a(&["--info"])), Ok(Command::Info));
        assert_eq!(
            parse_args(&a(&["--snapshot", "p.projekt", "o.png"])),
            Ok(Command::Snapshot { project: "p.projekt".into(), png: "o.png".into(), position: None, options: Default::default() })
        );
        assert!(parse_args(&a(&["--snapshot", "p.projekt"])).is_err());
        assert!(parse_args(&a(&["--bogus"])).is_err());
        assert_eq!(parse_args(&a(&["--codecs"])), Ok(Command::Codecs));
        assert_eq!(parse_args(&a(&["--bench-scene", "s.projekt"])), Ok(Command::BenchScene { output: "s.projekt".into() }));
        assert!(parse_args(&a(&["--bench-scene"])).is_err());
        assert!(parse_args(&a(&["--bench-scene", "a", "b"])).is_err());
        assert!(matches!(
            parse_args(&a(&["--export", "p.projekt", "o.mp4", "--duration", "2", "--fps", "30", "--size", "640x360"])),
            Ok(Command::Export { .. })
        ));
        assert!(parse_args(&a(&["--export", "p.projekt"])).is_err());
        assert_eq!(parse_args(&a(&["x.projekt"])), Ok(Command::Interface { project: Some("x.projekt".into()), without_mcp: false, without_update: false }));
    }

    #[test]
    fn catalog_json_is_parsed() {
        assert_eq!(parse_args(&a(&["--catalog-json"])), Ok(Command::Catalog { file: None }));
        assert_eq!(
            parse_args(&a(&["--catalog-json", "cat.json"])),
            Ok(Command::Catalog { file: Some("cat.json".into()) })
        );
        assert!(parse_args(&a(&["--catalog-json", "a.json", "b.json"])).is_err());
        assert!(parse_args(&a(&["--catalog-json", "--no-mcp-bogus"])).is_err());
    }

    #[test]
    fn catalog_writes_valid_nonempty_json() {
        let folder = std::env::temp_dir().join(format!("projekt-catalog-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("catalog.json");
        assert_eq!(launch(a(&["--catalog-json", file.to_str().unwrap()])), 0);
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let types = v["node_types"].as_array().expect("node_types");
        assert!(types.len() > 40, "{} types", types.len());
        for t in types {
            assert!(t["id"].as_str().is_some_and(|id| !id.is_empty()), "missing kind: {t}");
            assert!(t["label"].is_string() && t["category"].is_string(), "{t}");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn ableton_position_is_read_and_validated() {
        assert_eq!(
            parse_args(&a(&["--snapshot", "p.projekt", "o.png", "--snapshot-position", "12.5"])),
            Ok(Command::Snapshot { project: "p.projekt".into(), png: "o.png".into(), position: Some(12.5), options: Default::default() })
        );
        assert!(parse_args(&a(&["--snapshot", "p.projekt", "o.png", "--snapshot-position"])).is_err());
        assert!(parse_args(&a(&["--snapshot", "p.projekt", "o.png", "--snapshot-position", "-1"])).is_err());
        assert!(parse_args(&a(&["--snapshot", "p.projekt", "o.png", "--snapshot-position", "x"])).is_err());
        assert!(parse_args(&a(&["--snapshot", "p.projekt", "o.png", "--bogus"])).is_err());
    }

    #[test]
    fn simulation_options_are_read_and_validated() {
        let line = ["--snapshot", "p", "o.png", "--bpm", "183", "--link-slot", "5=stems/LOWs.wav", "--link-slot",
            r#"1={"level":0.5}"#, "--warmup", "8", "--snapshot-position", "16"];
        let Ok(Command::Snapshot { position, options, .. }) = parse_args(&a(&line)) else { panic!("snapshot expected") };
        assert_eq!((position, options.bpm, options.warmup), (Some(16.0), Some(183.0), Some(8.0)));
        assert_eq!(options.link_slots[0], LinkSlot { slot: 5, source: LinkSource::File("stems/LOWs.wav".into()) });
        assert!(matches!(&options.link_slots[1], LinkSlot { slot: 1, source: LinkSource::Values(v) } if v["level"] == [(0.0, 0.5)]));
        for bad in [
            &["--bpm", "0"][..],
            &["--bpm"],
            &["--warmup", "-1"],
            &["--warmup", "10000"],
            &["--link-slot", "17=a.wav"],
            &["--link-slot", "a.wav"],
            &["--link-slot", "1="],
            &["--link-slot", "1={\"volume\":1}"],
            &["--link-slot", "1=a.wav", "--link-slot", "1=b.wav"],
        ] {
            let mut line = vec!["--snapshot", "p", "o.png"];
            line.extend_from_slice(bad);
            assert!(parse_args(&a(&line)).is_err(), "{bad:?}");
        }
    }

    /// End to end: the level of a simulated slot and the tempo drive the colour of the output.
    #[test]
    fn simulated_slot_tempo_and_warmup_reach_the_render() {
        let json = r#"{"version":2,"next_id":4,"nodes":{
            "1":{"id":1,"kind":"audio.analysis","name":"Slot","position":[0.0,0.0],"params":{"source":{"Int":2},"slot":{"Int":3}}},
            "2":{"id":2,"kind":"texture.color","name":"Couleur","position":[0.0,0.0],"params":{"color":{"Color":[0.0,0.0,0.0,1.0]}},
                 "bindings":{"color.r":{"source":1,"channel":"level","scale":1.0,"offset":0.0}}},
            "3":{"id":3,"kind":"output.screen","name":"Sortie","position":[0.0,0.0],"params":{}}},
            "links":[{"from":{"node":2,"port":"output"},"to":{"node":3,"port":"input"}}],"resolution":[32,18]}"#;
        let g = Graph::from_json(json).unwrap();
        // Level rising from 0 at 0 s to 1 at 10 s: at 8 quarter notes, 4 s at 120 BPM, 8 s at 60.
        let mut options = SimulationOptions::default();
        link_slot_parsed(Some(r#"3={"level":[[0,0],[10,1]]}"#), &mut options.link_slots).unwrap();
        options.warmup = Some(1.0);
        for (bpm, expected) in [(None, 102), (Some(60.0), 204)] {
            options.bpm = bpm;
            let img = match render_framing(&g, None, SnapshotInstant::Position(8.0), None, &options, None) {
                Ok(img) => img,
                Err(e) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => {
                    eprintln!("test skipped (PROJEKT_NO_GPU=1): {e}");
                    return;
                }
                Err(e) => panic!("render impossible ({e}); set PROJEKT_NO_GPU=1 to skip this test"),
            };
            let red = i32::from(img.get_pixel(0, 0).0[0]);
            assert!((red - expected).abs() <= 2, "bpm {bpm:?}: {red} instead of {expected}");
        }
    }

    #[test]
    fn ableton_pendulums_example_renders_at_nonzero_position() {
        let g = Graph::from_json(include_str!("../../../tests/fixtures/pendules-ableton.projekt")).unwrap();
        let img = match render_at_position(&g, 300.0, None) {
            Ok(img) => img,
            Err(e) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => {
                eprintln!("test skipped (PROJEKT_NO_GPU=1): {e}");
                return;
            }
            Err(e) => panic!("render impossible ({e}); set PROJEKT_NO_GPU=1 to skip this test"),
        };
        assert!(img.pixels().any(|p| p.0[..3] != [0, 0, 0]));
    }

    #[test]
    fn feedback_example_shows_trails() {
        let g = Graph::from_json(include_str!("../../../tests/fixtures/retroaction.projekt")).unwrap();
        let (single, trails) = match (render_images(&g, 1.0, 1), render(&g, 1.0)) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => {
                eprintln!("test skipped (PROJEKT_NO_GPU=1): {e}");
                return;
            }
            (Err(e), _) | (_, Err(e)) => panic!("render impossible ({e})"),
        };
        let reads = |img: &image::RgbaImage| img.pixels().filter(|p| p.0[0] as u32 + p.0[1] as u32 + p.0[2] as u32 > 120).count();
        assert!(reads(&trails) > 2 * reads(&single).max(1), "{} vs {}", reads(&trails), reads(&single));
    }

    /// `warmup` 0 evaluates the frames of 0.8.1, without replay, whatever the scene and the other
    /// options.
    #[test]
    fn warmup_zero_plans_the_historical_render() {
        let feedback = Graph::from_json(include_str!("../../../tests/fixtures/retroaction.projekt")).unwrap();
        let moment = SnapshotInstant::Position(8.0);
        let mut options = SimulationOptions::default();
        let default = plan(&feedback, moment, &options, Some(90.0));
        assert_eq!((default.before, default.replay, default.wait_each), (120, true, true));
        options.warmup = Some(0.0);
        let historical = Plan {
            bpm: DEFAULT_BPM,
            time: 4.0,
            position: Some(8.0),
            before: SNAPSHOT_FRAMES - 1,
            replay: false,
            wait_each: false,
        };
        assert_eq!(plan(&feedback, moment, &options, Some(90.0)), historical);
        link_slot_parsed(Some(r#"3={"level":1}"#), &mut options.link_slots).unwrap();
        assert_eq!(plan(&feedback, moment, &options, None), historical);
        options.bpm = Some(60.0);
        assert_eq!(plan(&feedback, moment, &options, None), Plan { bpm: 60.0, time: 8.0, ..historical });
    }

    /// A scene with feedback is warmed up by default; `warmup` 0 gives the image of [`render`].
    #[test]
    fn warmup_replays_the_state_of_the_nodes() {
        let g = Graph::from_json(include_str!("../../../tests/fixtures/retroaction.projekt")).unwrap();
        let framing = |warmup| {
            let options = SimulationOptions { warmup, ..Default::default() };
            render_framing(&g, None, SnapshotInstant::Time(5.0), None, &options, None)
        };
        let renders = [render_images(&g, 5.0, 1), render(&g, 5.0), framing(Some(0.0)), framing(None)];
        let [alone, historical, zero, replayed] = match renders.into_iter().collect::<Result<Vec<_>, _>>() {
            Ok(images) => <[image::RgbaImage; 4]>::try_from(images).unwrap(),
            Err(e) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => {
                eprintln!("test skipped (PROJEKT_NO_GPU=1): {e}");
                return;
            }
            Err(e) => panic!("render impossible ({e})"),
        };
        assert!(zero == historical, "warmup 0 differs from the historical render");
        let reads = |img: &image::RgbaImage| img.pixels().filter(|p| p.0[0] as u32 + p.0[1] as u32 + p.0[2] as u32 > 120).count();
        assert!(reads(&replayed) > 2 * reads(&alone).max(1), "{} vs {}", reads(&replayed), reads(&alone));
    }

    /// A video project renders without a window: `--snapshot` waits for the decoder's first frame
    /// (instead of rendering black), in free mode as in locked mode.
    #[test]
    fn video_snapshot_renders_the_video() {
        let folder = std::env::temp_dir().join(format!("projekt-snapshot-video-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mp4 = folder.join("testpattern.mp4");
        let ffmpeg = std::process::Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25"])
            .args(["-t", "2", "-c:v", "mpeg4", "-pix_fmt", "yuv420p"])
            .arg(&mp4)
            .status();
        if !ffmpeg.is_ok_and(|s| s.success()) {
            eprintln!("test skipped: ffmpeg unavailable");
            return;
        }
        for mode in [0, 1] {
            let json = format!(
                r#"{{"version":2,"next_id":3,"nodes":{{"1":{{"id":1,"kind":"texture.video","name":"Vidéo","position":[0.0,0.0],"params":{{"file":{{"Text":"{}"}},"time_mode":{{"Int":{mode}}},"playing":{{"Bool":true}}}}}},"2":{{"id":2,"kind":"output.screen","name":"Sortie","position":[300.0,0.0],"params":{{}}}}}},"links":[{{"from":{{"node":1,"port":"output"}},"to":{{"node":2,"port":"input"}}}}],"resolution":[320,180]}}"#,
                mp4.display()
            );
            let g = Graph::from_json(&json).unwrap();
            let img = match render_from(&g, 1.0, None) {
                Ok(img) => img,
                Err(e) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => {
                    eprintln!("test skipped (PROJEKT_NO_GPU=1): {e}");
                    return;
                }
                Err(e) => panic!("render impossible ({e}); set PROJEKT_NO_GPU=1 to skip this test"),
            };
            assert!(img.pixels().any(|p| p.0[..3] != [0, 0, 0]), "mode {mode}: black image");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn demo_renders_without_window() {
        let g = Graph::from_json(crate::project::DEMO).unwrap();
        let img = match render(&g, 1.0) {
            Ok(img) => img,
            Err(e) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => {
                eprintln!("test skipped (PROJEKT_NO_GPU=1): {e}");
                return;
            }
            Err(e) => panic!("render impossible ({e}); set PROJEKT_NO_GPU=1 to skip this test"),
        };
        assert_eq!((img.width(), img.height()), (1280, 720));
        assert!(img.pixels().any(|p| p.0[..3] != [0, 0, 0]));
    }
}
