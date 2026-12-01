//! Command line: `--info`, `--snapshot <project> <png> [--snapshot-position <quarter notes>]`,
//! `--catalog-json [file]` (node catalog, no window or GPU), otherwise the interface.
//! `--no-mcp` (or PROJEKT_MCP=0) prevents the built-in MCP server from starting.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use projekt_engine::{Engine, new_headless};
use projekt_graph::{Graph, NodeId};
use projekt_mcp::Instant as SnapshotInstant;
use projekt_link::{LinkSnapshot, LinkState, TransportSnapshot};

use crate::gpu;

#[derive(Debug, PartialEq)]
pub enum Command {
    Interface { project: Option<PathBuf>, without_mcp: bool, without_update: bool },
    Info,
    /// `position`: simulated Ableton transport position, in quarter notes (absent: no Ableton state).
    Snapshot { project: PathBuf, png: PathBuf, position: Option<f64> },
    /// Node type catalog as JSON: on standard output if `file` is absent.
    Catalog { file: Option<PathBuf> },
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
                Some(other) => return Err(format!("option inconnue : {other} (voir --help)")),
            };
            match it.next() {
                None => Ok(Command::Catalog { file }),
                Some(_) => Err(USAGE_CATALOG.into()),
            }
        }
        Some("--help" | "-h") => Ok(Command::Help),
        Some("--version" | "-V") => Ok(Command::Version),
        Some("--snapshot") => {
            let (Some(p), Some(o)) = (it.next(), it.next()) else {
                return Err(USAGE_SNAPSHOT.into());
            };
            let position = match it.next() {
                None => None,
                Some("--snapshot-position") => Some(position_parsed(it.next())?),
                Some(other) => return Err(format!("option inconnue : {other} (voir --help)")),
            };
            Ok(Command::Snapshot { project: p.into(), png: o.into(), position })
        }
        Some(o) if o.starts_with('-') => Err(format!("option inconnue : {o} (voir --help)")),
        Some(path) => Ok(Command::Interface { project: Some(path.into()), without_mcp, without_update }),
    }
}

const USAGE_CATALOG: &str = "usage : projekt --catalog-json [fichier.json]";

const USAGE_SNAPSHOT: &str = "usage : projekt --snapshot <projet.projekt> <sortie.png> [--snapshot-position <noires>]";

/// Position given to `--snapshot-position`: a finite, non-negative number of quarter notes.
fn position_parsed(value: Option<&str>) -> Result<f64, String> {
    let error = || "--snapshot-position attend une position en noires (nombre positif ou nul)".to_string();
    let v: f64 = value.ok_or_else(error)?.parse().map_err(|_| error())?;
    if v.is_finite() && v >= 0.0 { Ok(v) } else { Err(error()) }
}

const HELP: &str = "Projekt, création visuelle temps réel

Usage :
  projekt [projet.projekt]                   ouvre l'interface
  projekt --info                             affiche l'adaptateur GPU choisi, puis quitte
  projekt --snapshot <projet> <sortie.png> [--snapshot-position <noires>]
                                             rend la sortie sans fenêtre, puis quitte ;
                                             avec --snapshot-position, le transport Ableton
                                             simulé est arrêté à cette position (en noires)
  projekt --catalog-json [fichier.json]    écrit le catalogue de tous les types de nœuds (JSON)
                                             sur la sortie standard ou dans le fichier, puis quitte
                                             (aucune fenêtre, aucun GPU)
  --no-mcp                                 ne démarre pas le serveur MCP (127.0.0.1:47811)
  --no-update                         ne cherche pas de nouvelle version au démarrage
  --version                                  affiche la version, puis quitte

Environnement : PROJEKT_BACKEND=vulkan|dx12|metal|gl force le backend graphique.
                PROJEKT_MCP=0 désactive le serveur MCP ; PROJEKT_MCP_PORT change son port.
                PROJEKT_UPDATE=0 désactive la vérification des mises à jour ;
                PROJEKT_UPDATE_URL change l'adresse du manifeste (voir docs/mises-a-jour.md).";

/// Runs the command and returns the process exit code.
pub fn launch(args: Vec<String>) -> i32 {
    let cmd = match parse_args(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return 2;
        }
    };
    let r = match cmd {
        Command::Help => {
            println!("{HELP}");
            Ok(())
        }
        Command::Version => {
            println!("Projekt {}", crate::version());
            Ok(())
        }
        Command::Info => info(),
        Command::Snapshot { project, png, position } => snapshot(&project, &png, position),
        Command::Catalog { file } => catalog(file.as_deref()),
        Command::Interface { project, without_mcp, without_update } => {
            let mcp_env = std::env::var(crate::mcp::VARIABLE_ACTIVATION).ok();
            let update_env = std::env::var(crate::update::VARIABLE_ACTIVATION).ok();
            let without_update_check = without_update || update_env.as_deref().map(str::trim) == Some("0");
            crate::app::launch(project, crate::mcp::request_active(without_mcp, mcp_env.as_deref()), without_update_check)
        }
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("erreur : {e}");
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
        .map_err(|e| format!("catalogue : {e}"))?;
    match file {
        None => println!("{text}"),
        Some(path) => {
            std::fs::write(path, format!("{text}\n")).map_err(|e| format!("écriture de {} : {e}", path.display()))?;
            println!("{} écrit", path.display());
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
    render_images_with(graph, None, time, images, folder, None)
}

/// Like [`render`], with the Ableton transport stopped at `position` (in quarter notes):
/// the `ableton.*` nodes read this simulated state, as during a Live session.
///
/// The project time is the position converted to seconds at the simulated tempo ([`BPM_SNAPSHOT`]):
/// video nodes in locked mode thus seek the same position as the transport.
pub fn render_at_position(graph: &Graph, position: f64, folder: Option<&Path>) -> Result<image::RgbaImage, String> {
    render_framing(graph, None, SnapshotInstant::Position(position), folder)
}

/// Renders `node` (or the project output if `None`) at instant `moment`, like `--snapshot` and
/// `--snapshot-position`, in a separate engine: the visible state (temporal nodes, feedback,
/// transport) is untouched. A position gives a stopped Ableton transport, and the project
/// time is derived from it at the simulated tempo.
pub fn render_framing(
    graph: &Graph,
    node: Option<NodeId>,
    moment: SnapshotInstant,
    folder: Option<&Path>,
) -> Result<image::RgbaImage, String> {
    match moment {
        SnapshotInstant::Time(t) => render_images_with(graph, node, t, SNAPSHOT_FRAMES, folder, None),
        SnapshotInstant::Position(p) => {
            let time = (p * 60.0 / BPM_SNAPSHOT) as f32;
            render_images_with(graph, node, time, SNAPSHOT_FRAMES, folder, Some(transport_stopped(p)))
        }
    }
}

/// Tempo of the transport simulated by `--snapshot-position`.
const BPM_SNAPSHOT: f64 = 120.0;

/// Maximum wait for a video's first frame before a `--snapshot`.
pub const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(10);

/// Simulated Ableton state: transport stopped at `position` (quarter notes), hence no extrapolation,
/// and no notes or macros. A render at a given position is thus deterministic.
fn transport_stopped(position: f64) -> LinkSnapshot {
    let mut state = LinkState::default();
    state.transport = TransportSnapshot {
        playing: false,
        bpm: BPM_SNAPSHOT as f32,
        beats: position,
        num: 4,
        den: 4,
        received_at: None,
    };
    LinkSnapshot { state, at: Instant::now() }
}

fn render_images_with(
    graph: &Graph,
    node: Option<NodeId>,
    time: f32,
    images: u32,
    folder: Option<&Path>,
    ableton: Option<LinkSnapshot>,
) -> Result<image::RgbaImage, String> {
    let output = match node {
        Some(n) if graph.node(n).is_some() => n,
        Some(n) => return Err(format!("nœud {} introuvable", n.0)),
        None => {
            graph
                .nodes()
                .find(|n| n.kind == "output.screen")
                .ok_or("le projet n'a pas de nœud output.screen")?
                .id
        }
    };
    let h = new_headless().map_err(|e| e.to_string())?;
    let mut engine = Engine::new(h.device, h.queue);
    engine.set_project_folder(folder);
    engine.set_ableton(ableton);
    let images = images.max(1);
    for k in (0..images).rev() {
        let t = time - k as f32 / 30.0;
        engine.evaluate(graph, t, &[output]).map_err(|e| e.to_string())?;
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
                    "warning: node « {name} »: first frame not decoded after {} s, the render may be black",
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
            eprintln!("warning: node « {} » in error: {e}", n.name);
        }
    }
    engine.read_rgba8(output).map_err(|e| e.to_string())
}

fn snapshot(project: &Path, png: &Path, position: Option<f64>) -> Result<(), String> {
    let text = std::fs::read_to_string(project).map_err(|e| format!("lecture de {} : {e}", project.display()))?;
    let graph = Graph::from_json(&text).map_err(|e| format!("{} : {e}", project.display()))?;
    let img = match position {
        Some(p) => render_at_position(&graph, p, project.parent())?,
        None => render_from(&graph, 1.0, project.parent())?,
    };
    img.save(png).map_err(|e| format!("écriture de {} : {e}", png.display()))?;
    println!("{} écrit ({}x{})", png.display(), img.width(), img.height());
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
            Ok(Command::Snapshot { project: "p.projekt".into(), png: "o.png".into(), position: None })
        );
        assert!(parse_args(&a(&["--snapshot", "p.projekt"])).is_err());
        assert!(parse_args(&a(&["--bogus"])).is_err());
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
            Ok(Command::Snapshot { project: "p.projekt".into(), png: "o.png".into(), position: Some(12.5) })
        );
        assert!(parse_args(&a(&["--snapshot", "p.projekt", "o.png", "--snapshot-position"])).is_err());
        assert!(parse_args(&a(&["--snapshot", "p.projekt", "o.png", "--snapshot-position", "-1"])).is_err());
        assert!(parse_args(&a(&["--snapshot", "p.projekt", "o.png", "--snapshot-position", "x"])).is_err());
        assert!(parse_args(&a(&["--snapshot", "p.projekt", "o.png", "--bogus"])).is_err());
    }

    #[test]
    fn ableton_pendulums_example_renders_at_nonzero_position() {
        let g = Graph::from_json(include_str!("../../../examples/v3/pendules-ableton.projekt")).unwrap();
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
        let g = Graph::from_json(include_str!("../../../examples/v3/retroaction.projekt")).unwrap();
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
