//! Test helpers of the visual bench (`scripts/gui-test.sh`).
//!
//! Inactive unless `PROJEKT_GUI_TEST=1`: without this variable, [`Positions::from_env`] returns
//! `None` and the editor writes nothing more than before.
//!
//! With `PROJEKT_GUI_TEST_POSITIONS=<file>`, the editor writes as JSON, on each frame where they
//! change, the editor area and the on-screen position of the headers of the nodes of the
//! displayed level. A scenario can thus find a node by its name and double-click its header.
//! Coordinates are in egui points, relative to the window; `scale` gives the pixels per point.
//!
//! The same variables enable the painted-output detector ([`install_detector`]): clipped texts,
//! overlapping texts and elements leaving the window, written next to the positions file.

use std::path::{Path, PathBuf};

use egui::Rect;
use projekt_graph::NodeId;
use serde_json::{Value, json};

pub const ENABLE_VAR: &str = "PROJEKT_GUI_TEST";
pub const POSITIONS_VAR: &str = "PROJEKT_GUI_TEST_POSITIONS";

/// Variable that enables the per-frame cost measurement (`PROJEKT_PROFILE=1`, or `gpu`): one line
/// per second on the error output, see docs/gui-test.md.
pub const PROFILE_VAR: &str = "PROJEKT_PROFILE";

/// Is the application driven by the visual bench?
pub fn enabled() -> bool {
    std::env::var(ENABLE_VAR).is_ok_and(|v| v == "1")
}

/// Averages, over one second, of the per-frame cost (milliseconds) of the stages of a frame.
pub struct Profile {
    /// Wait for the GPU work to finish on each frame (`PROJEKT_PROFILE=gpu`) to count its cost.
    pub gpu: bool,
    from: std::time::Instant,
    frames: u32,
    /// Sum per stage: engine evaluation, previews, node editor, whole frame.
    sum: [f64; 4],
    evaluated: u64,
}

impl Profile {
    pub fn from_env() -> Option<Self> {
        let v = std::env::var(PROFILE_VAR).ok();
        matches!(v.as_deref(), Some("1" | "gpu"))
            .then(|| Self { gpu: v.as_deref() == Some("gpu"), from: std::time::Instant::now(), frames: 0, sum: [0.0; 4], evaluated: 0 })
    }

    /// Records a frame: durations in milliseconds (evaluation, previews, editor, total) and
    /// number of evaluated nodes.
    pub fn image(&mut self, ms: [f64; 4], evaluated: usize) {
        self.frames += 1;
        self.evaluated += evaluated as u64;
        for (s, m) in self.sum.iter_mut().zip(ms) {
            *s += m;
        }
        let elapsed = self.from.elapsed().as_secs_f64();
        if elapsed >= 1.0 {
            let n = f64::from(self.frames);
            eprintln!(
                "profile: {:.0} fps | evaluation {:.2} ms | previews {:.2} ms | editor {:.2} ms | frame {:.2} ms | {:.0} nodes evaluated/frame",
                n / elapsed,
                self.sum[0] / n,
                self.sum[1] / n,
                self.sum[2] / n,
                self.sum[3] / n,
                self.evaluated as f64 / n,
            );
            *self = Self { gpu: self.gpu, from: std::time::Instant::now(), frames: 0, sum: [0.0; 4], evaluated: 0 };
        }
    }
}

/// Writing of the node positions: target file and last written content (to rewrite only
/// the changes).
pub struct Positions {
    path: PathBuf,
    last: String,
}

impl Positions {
    /// The test helpers as given by the environment variables.
    pub fn from_env() -> Option<Self> {
        let enable = std::env::var(ENABLE_VAR).ok();
        let path = std::env::var_os(POSITIONS_VAR).map(PathBuf::from);
        Self::from(enable.as_deref(), path)
    }

    /// The test helpers: active only if `enable` is `1` and a positions file is given.
    pub fn from(enable: Option<&str>, path: Option<PathBuf>) -> Option<Self> {
        if enable != Some("1") {
            return None;
        }
        Some(Self { path: path?, last: String::new() })
    }

    /// File drop requested by a scenario (the private X server cannot simulate a drag and drop
    /// coming from the file manager): the scenario writes the paths, one per line, into
    /// `<positions file>.drop`. The file is read then deleted.
    pub fn drop_request(&self) -> Vec<PathBuf> {
        let file = self.path.with_extension("json.drop");
        let Ok(text) = std::fs::read_to_string(&file) else {
            return vec![];
        };
        let _ = std::fs::remove_file(&file);
        text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect()
    }

    /// Writes the editor area, the view zoom and the `titles` headers (identifier, name, rectangle)
    /// if their content changed. Atomic write: the scenario never reads a partial file.
    pub fn write(&mut self, area: Rect, scale: f32, zoom: f32, titles: &[(NodeId, String, Rect)]) -> Result<(), String> {
        self.write_state(area, scale, zoom, titles, &State::default())
    }

    /// Like [`Self::write`], with the interface state (panel, level, frames, tree).
    pub fn write_state(&mut self, area: Rect, scale: f32, zoom: f32, titles: &[(NodeId, String, Rect)], state: &State) -> Result<(), String> {
        let list = |l: &[(NodeId, String, Rect)]| -> Vec<Value> {
            l.iter().map(|(id, name, r)| json!({ "id": id.0, "name": name, "rect": rect_json(*r) })).collect()
        };
        let text = json!({
            "scale": scale,
            "zoom": zoom,
            "area": rect_json(area),
            "nodes": list(titles),
            "frames": list(&state.frames),
            "tree": list(&state.tree),
            "panel": state.panel,
            "level": state.level,
            "up_button": state.up.map(rect_json),
            "ableton_status": state.ableton.map(rect_json),
            "audio_source": state.source_audio.map(rect_json),
        })
        .to_string();
        if text == self.last {
            return Ok(());
        }
        write_atomic(&self.path, &text)?;
        self.last = text;
        Ok(())
    }
}

/// Interface state recorded for the scenarios: node shown in the parameters panel, open level,
/// whole node frames, tree rows, "Remonter" (up) button and "Son à analyser" list.
#[derive(Default)]
pub struct State {
    pub panel: Option<String>,
    pub level: String,
    pub frames: Vec<(NodeId, String, Rect)>,
    pub tree: Vec<(NodeId, String, Rect)>,
    pub up: Option<Rect>,
    /// Ableton state of the tool bar (its text changes with the state of Projekt Link).
    pub ableton: Option<Rect>,
    /// "Son à analyser" list of the panel (`audio.analysis` node), if it is displayed.
    pub source_audio: Option<Rect>,
}

fn rect_json(r: Rect) -> Value {
    json!({ "x": r.min.x, "y": r.min.y, "width": r.width(), "height": r.height() })
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("writing {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("writing {}: {e}", path.display()))
}

// --- Painted-output defect detector ---------------------------------------------------------------
//
// Active only with `PROJEKT_GUI_TEST=1` and a positions file: [`install_detector`] registers an
// egui plugin that, at the end of each pass of the main window, reads every shape painted on every
// layer and records three kinds of defects (see docs/gui-test.md, "Détecteur"):
//
// - `clipped`: a text whose ink box sticks out of its clip rectangle (the text is cut);
// - `overlap`: two texts of the same layer whose visible parts overlap;
// - `offscreen`: an interface element that leaves the window.
//
// The pure functions ([`clip_cut`], [`overlap`], [`leaves`], [`detect`]) take plain rectangles and
// are unit tested; the plugin only gathers the shapes.

/// Tolerance (points) of the containment tests: half-pixel strokes and rounding never count.
pub const TOLERANCE: f32 = 1.0;
/// Smallest overlap (points, on each axis) counted between two texts: rows that merely touch do not.
pub const OVERLAP_MIN: f32 = 2.0;
/// Shortest delay between two writes of the visible texts file (it changes on most frames).
const TEXTS_PERIOD: std::time::Duration = std::time::Duration::from_millis(200);

/// Sides of a rectangle cut by its clip rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cut {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

impl Cut {
    pub fn any(self) -> bool {
        self.left || self.right || self.top || self.bottom
    }

    /// Cut only above and/or below: what a vertical scroll area does to its partly visible rows.
    pub fn vertical_only(self) -> bool {
        (self.top || self.bottom) && !self.left && !self.right
    }
}

/// Sides of `rect` cut by `clip`, or `None` if `rect` is entirely visible, or entirely hidden
/// (culled: nothing of it is painted, so nothing looks cut).
pub fn clip_cut(rect: Rect, clip: Rect) -> Option<Cut> {
    if !rect.intersects(clip) || rect.intersect(clip).area() <= 0.0 {
        return None;
    }
    let cut = Cut {
        left: rect.min.x < clip.min.x - TOLERANCE,
        right: rect.max.x > clip.max.x + TOLERANCE,
        top: rect.min.y < clip.min.y - TOLERANCE,
        bottom: rect.max.y > clip.max.y + TOLERANCE,
    };
    cut.any().then_some(cut)
}

/// Do two visible text boxes overlap by more than [`OVERLAP_MIN`] on both axes?
pub fn overlap(a: Rect, b: Rect) -> bool {
    let i = a.intersect(b);
    i.width() > OVERLAP_MIN && i.height() > OVERLAP_MIN
}

/// Does `rect`, at least partly on screen, leave the `screen` rectangle?
pub fn leaves(rect: Rect, screen: Rect) -> bool {
    rect.is_positive() && rect.intersects(screen) && !screen.expand(TOLERANCE).contains_rect(rect)
}

/// Is `rect` cut by the window edge itself, i.e. does it leave `screen` on a side where its `clip`
/// rectangle reaches the window edge? (Elsewhere, an inner clip rectangle cuts it first: that is
/// a `clipped` text, not an element out of the window.)
pub fn cut_by_window(rect: Rect, clip: Rect, screen: Rect) -> bool {
    if !leaves(rect, screen) {
        return false;
    }
    (rect.min.x < screen.min.x - TOLERANCE && clip.min.x <= screen.min.x + TOLERANCE)
        || (rect.max.x > screen.max.x + TOLERANCE && clip.max.x >= screen.max.x - TOLERANCE)
        || (rect.min.y < screen.min.y - TOLERANCE && clip.min.y <= screen.min.y + TOLERANCE)
        || (rect.max.y > screen.max.y + TOLERANCE && clip.max.y >= screen.max.y - TOLERANCE)
}

/// Is a text cut by `clip` cut only where `clip` reaches the edge of the editor `canvas`? A note
/// or a frame of the node editor is drawn in its own layer, its clip rectangle being its own box
/// intersected with the canvas: past the canvas edge it is cut on purpose, like the nodes. A text
/// cut by its own box inside the canvas is not.
pub fn cut_by_canvas(cut: Cut, clip: Rect, canvas: Rect) -> bool {
    let near = |a: f32, b: f32| (a - b).abs() <= TOLERANCE;
    canvas.expand(TOLERANCE).contains_rect(clip)
        && (!cut.left || near(clip.min.x, canvas.min.x))
        && (!cut.right || near(clip.max.x, canvas.max.x))
        && (!cut.top || near(clip.min.y, canvas.min.y))
        && (!cut.bottom || near(clip.max.y, canvas.max.y))
}

/// Publishes the editor canvas rectangle of this pass, for the detector (see [`cut_by_canvas`]).
pub fn publish_canvas(ctx: &egui::Context, canvas: Rect) {
    ctx.data_mut(|d| d.insert_temp(canvas_id(), Some(canvas)));
}

fn canvas_id() -> egui::Id {
    egui::Id::NULL.with("projekt_gui_test_canvas")
}

/// One painted element, in window coordinates (points).
#[derive(Clone, Debug)]
pub struct Painted {
    /// Text of the element (`None`: a filled or outlined rectangle).
    pub text: Option<String>,
    /// Galley the row belongs to: rows of the same text are never compared with each other.
    pub group: usize,
    /// Ink box of a text row, or rectangle of a shape.
    pub rect: Rect,
    /// Clip rectangle of the shape.
    pub clip: Rect,
    /// Layer (egui `LayerId`, short form) and its paint order (back to front).
    pub layer: String,
    pub order: usize,
    /// The layer is a zoomable / pannable canvas (e.g. the node editor): its content is cut on
    /// purpose by the canvas edges, so its cut texts are marked, not counted.
    pub canvas: bool,
    /// The text was elided ("…") by its layout to fit its width.
    pub elided: bool,
}

impl Painted {
    /// Part of the element actually painted.
    pub fn visible(&self) -> Rect {
        self.rect.intersect(self.clip)
    }
}

/// A defect found in the painted output.
#[derive(Clone, Debug, PartialEq)]
pub struct Defect {
    /// `clipped`, `overlap` or `offscreen`.
    pub kind: &'static str,
    pub text: String,
    /// Second text of an `overlap`.
    pub other: Option<String>,
    pub rect: Rect,
    pub clip: Rect,
    pub layer: String,
    /// `None` for a defect, otherwise why it may be intended and needs a look rather than a fix:
    /// `scroll?` (cut only above or below: probably a row half out of a scroll area), `canvas`
    /// (cut by the edge of a zoomable canvas), `elided` (shortened with "…" by its own layout).
    pub mark: Option<&'static str>,
}

impl Defect {
    pub fn json(&self) -> Value {
        json!({
            "kind": self.kind,
            "text": self.text,
            "other": self.other,
            "rect": rect_json(self.rect),
            "clip": rect_json(self.clip),
            "layer": self.layer,
            "mark": self.mark,
        })
    }
}

/// Defects of a frame: `items` in paint order, `screen` the window content rectangle, `canvas`
/// the node editor canvas when it is shown.
pub fn detect(items: &[Painted], screen: Rect, canvas: Option<Rect>) -> Vec<Defect> {
    let mut defects = Vec::new();
    let defect = |kind, p: &Painted, mark| Defect {
        kind,
        text: p.text.clone().unwrap_or_default(),
        other: None,
        rect: p.rect,
        clip: p.clip,
        layer: p.layer.clone(),
        mark,
    };
    // Rectangles leaving the window: one defect per layer (the union), not one per shape.
    let mut out_of_window: Vec<(usize, Rect, String)> = Vec::new();
    for p in items {
        let visible = p.visible();
        if !visible.is_positive() {
            continue;
        }
        if !p.canvas && cut_by_window(p.rect, p.clip, screen) {
            if p.text.is_some() {
                defects.push(defect("offscreen", p, None));
            } else {
                match out_of_window.iter_mut().find(|(o, _, _)| *o == p.order) {
                    Some((_, r, _)) => *r = r.union(p.rect),
                    None => out_of_window.push((p.order, p.rect, p.layer.clone())),
                }
            }
            continue;
        }
        if p.text.is_some() {
            if let Some(cut) = clip_cut(p.rect, p.clip) {
                let mark = if p.canvas || canvas.is_some_and(|c| cut_by_canvas(cut, p.clip, c)) {
                    Some("canvas")
                } else if cut.vertical_only() {
                    Some("scroll?")
                } else {
                    None
                };
                defects.push(defect("clipped", p, mark));
            } else if p.elided {
                defects.push(defect("clipped", p, Some("elided")));
            }
        }
    }
    for (_, rect, layer) in out_of_window {
        defects.push(Defect { kind: "offscreen", text: String::new(), other: None, rect, clip: screen, layer, mark: None });
    }
    // Overlapping texts of the same layer: sweep on the left edge.
    let mut texts: Vec<(&Painted, Rect)> = items
        .iter()
        .filter(|p| p.text.is_some())
        .map(|p| (p, p.visible()))
        .filter(|(_, v)| v.is_positive())
        .collect();
    texts.sort_by(|a, b| a.1.min.x.total_cmp(&b.1.min.x));
    for (i, (a, ra)) in texts.iter().enumerate() {
        for (b, rb) in &texts[i + 1..] {
            if rb.min.x >= ra.max.x - OVERLAP_MIN {
                break;
            }
            if a.order != b.order || a.group == b.group || !overlap(*ra, *rb) {
                continue;
            }
            // The same text painted twice at the same place (a shadow, a glow) does not look overlapped.
            if a.text == b.text && (ra.min - rb.min).length() < OVERLAP_MIN {
                continue;
            }
            defects.push(Defect {
                kind: "overlap",
                text: a.text.clone().unwrap_or_default(),
                other: b.text.clone(),
                rect: ra.intersect(*rb),
                clip: a.clip,
                layer: a.layer.clone(),
                // Overlaps count even on a canvas: two texts of one node, or two nodes, on top of
                // each other are a layout defect at that zoom.
                mark: None,
            });
        }
    }
    defects
}

/// Elements painted during the current pass of `ctx`, in paint order (window coordinates).
fn painted(ctx: &egui::Context) -> Vec<Painted> {
    let mut layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
    if !layers.contains(&egui::LayerId::background()) {
        layers.insert(0, egui::LayerId::background());
    }
    let mut items = Vec::new();
    let mut group = 0;
    for (order, layer) in layers.iter().enumerate() {
        let to_global = ctx.layer_transform_to_global(*layer).unwrap_or_default();
        // A transformed layer, or a background sub-layer (the node editor draws its scene on its
        // own background layer), is a pannable canvas: its edges cut its content on purpose.
        let canvas = to_global != egui::emath::TSTransform::IDENTITY
            || (layer.order == egui::Order::Background && *layer != egui::LayerId::background());
        let shapes: Vec<egui::epaint::ClippedShape> = ctx.graphics(|g| g.get(*layer).map(|l| l.all_entries().cloned().collect()).unwrap_or_default());
        let name = layer.short_debug_format();
        for clipped in shapes {
            let clip = to_global.mul_rect(clipped.clip_rect);
            let mut stack = vec![clipped.shape];
            while let Some(shape) = stack.pop() {
                match shape {
                    egui::Shape::Vec(v) => stack.extend(v),
                    egui::Shape::Text(t) => {
                        let text = t.galley.text().trim();
                        if text.is_empty() || t.opacity_factor <= 0.0 || t.angle != 0.0 {
                            continue;
                        }
                        group += 1;
                        for row in &t.galley.rows {
                            let ink = row.row.visuals.mesh_bounds;
                            if !ink.is_positive() {
                                continue;
                            }
                            let rect = to_global.mul_rect(ink.translate(row.pos.to_vec2() + t.pos.to_vec2()));
                            items.push(Painted { text: Some(text.to_string()), group, rect, clip, layer: name.clone(), order, canvas, elided: t.galley.elided });
                        }
                    }
                    egui::Shape::Rect(r) if r.blur_width <= 0.0 && (r.fill.a() > 0 || (r.stroke.width > 0.0 && r.stroke.color.a() > 0)) => {
                        group += 1;
                        items.push(Painted { text: None, group, rect: to_global.mul_rect(r.rect), clip, layer: name.clone(), order, canvas, elided: false });
                    }
                    _ => {}
                }
            }
        }
    }
    items
}

/// Registers the detector on `ctx` if the test helpers are enabled (`PROJEKT_GUI_TEST=1` and
/// `PROJEKT_GUI_TEST_POSITIONS`). Next to the positions file `<name>.json`, it writes
/// `<name>.defects.json` (defects of the last frame, when they change) and `<name>.texts.json`
/// (visible texts, used by the `…-text` actions of the scenarios).
pub fn install_detector(ctx: &egui::Context) {
    let enable = std::env::var(ENABLE_VAR).ok();
    let path = std::env::var_os(POSITIONS_VAR).map(PathBuf::from);
    if let Some(d) = Detector::from(enable.as_deref(), path) {
        ctx.add_plugin(d);
    }
}

/// The detector plugin (see [`install_detector`]).
pub struct Detector {
    defects: PathBuf,
    texts: PathBuf,
    last_defects: String,
    last_texts: String,
    texts_written: Option<std::time::Instant>,
}

impl Detector {
    pub fn from(enable: Option<&str>, positions: Option<PathBuf>) -> Option<Self> {
        if enable != Some("1") {
            return None;
        }
        let positions = positions?;
        Some(Self {
            defects: positions.with_extension("defects.json"),
            texts: positions.with_extension("texts.json"),
            last_defects: String::new(),
            last_texts: String::new(),
            texts_written: None,
        })
    }

    fn frame(&mut self, ctx: &egui::Context) {
        if ctx.viewport_id() != egui::ViewportId::ROOT {
            return;
        }
        let screen = ctx.content_rect();
        let items = painted(ctx);
        // The canvas of this pass only: a view without the editor publishes none.
        let canvas = ctx.data_mut(|d| d.remove_temp::<Option<Rect>>(canvas_id())).flatten();
        let defects = detect(&items, screen, canvas);
        let text = json!({
            "screen": rect_json(screen),
            "defects": defects.iter().map(Defect::json).collect::<Vec<_>>(),
        })
        .to_string();
        if text != self.last_defects {
            if let Err(e) = write_atomic(&self.defects, &text) {
                eprintln!("gui-test: {e}");
            }
            self.last_defects = text;
        }
        if self.texts_written.is_some_and(|t| t.elapsed() < TEXTS_PERIOD) {
            return;
        }
        let texts: Vec<Value> = items
            .iter()
            .filter(|p| p.text.is_some() && p.visible().is_positive())
            .map(|p| json!({ "text": p.text, "rect": rect_json(p.visible()), "layer": p.layer, "order": p.order }))
            .collect();
        let text = json!({ "scale": ctx.pixels_per_point(), "texts": texts }).to_string();
        if text != self.last_texts {
            if let Err(e) = write_atomic(&self.texts, &text) {
                eprintln!("gui-test: {e}");
            }
            self.last_texts = text;
            self.texts_written = Some(std::time::Instant::now());
        }
    }
}

impl egui::Plugin for Detector {
    fn debug_name(&self) -> &'static str {
        "projekt gui-test detector"
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.frame(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactive_without_the_variable() {
        assert!(Positions::from(None, Some("p.json".into())).is_none());
        assert!(Positions::from(Some("0"), Some("p.json".into())).is_none());
        assert!(Positions::from(Some("1"), None).is_none());
        assert!(Positions::from(Some("1"), Some("p.json".into())).is_some());
    }

    #[test]
    fn the_requested_drop_is_read_then_deleted() {
        let folder =
            std::env::temp_dir().join(format!("projekt-gui-test-drop-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("positions.json");
        let p = Positions::from(Some("1"), Some(path.clone())).unwrap();
        assert!(p.drop_request().is_empty());
        std::fs::write(
            folder.join("positions.json.drop"),
            "/a/b.mp3\n\n /c/d.png \n",
        )
        .unwrap();
        assert_eq!(
            p.drop_request(),
            vec![PathBuf::from("/a/b.mp3"), PathBuf::from("/c/d.png")]
        );
        assert!(p.drop_request().is_empty());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn writes_the_titles_without_rewriting_identical_content() {
        let folder = std::env::temp_dir().join(format!("projekt-gui-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("positions.json");
        let mut p = Positions::from(Some("1"), Some(path.clone())).unwrap();
        let area = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
        let titles = [(NodeId(7), "Bruit de repli".to_string(), Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(90.0, 18.0)))];
        p.write(area, 1.0, 1.0, &titles).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let json: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(json["nodes"][0]["name"], "Bruit de repli");
        assert_eq!(json["nodes"][0]["id"], 7);
        assert_eq!(json["nodes"][0]["rect"]["width"], 90.0);
        assert_eq!(json["area"]["height"], 600.0);
        std::fs::remove_file(&path).unwrap();
        p.write(area, 1.0, 1.0, &titles).unwrap();
        assert!(!path.exists(), "identical content is not rewritten");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h))
    }

    fn text(t: &str, group: usize, rect: Rect, clip: Rect, order: usize) -> Painted {
        Painted { text: Some(t.into()), group, rect, clip, layer: format!("L{order}"), order, canvas: false, elided: false }
    }

    const SCREEN: Rect = Rect { min: egui::pos2(0.0, 0.0), max: egui::pos2(1600.0, 900.0) };

    #[test]
    fn a_text_inside_its_clip_is_not_cut() {
        assert_eq!(clip_cut(r(10.0, 10.0, 50.0, 12.0), r(0.0, 0.0, 100.0, 100.0)), None);
        // Within the tolerance: half-pixel overhangs do not count.
        assert_eq!(clip_cut(r(-0.5, 10.0, 50.0, 12.0), r(0.0, 0.0, 100.0, 100.0)), None);
    }

    #[test]
    fn a_text_out_of_its_clip_is_cut_on_the_right_sides() {
        let cut = clip_cut(r(80.0, 10.0, 50.0, 12.0), r(0.0, 0.0, 100.0, 100.0)).unwrap();
        assert!(cut.right && !cut.left && !cut.top && !cut.bottom);
        assert!(!cut.vertical_only());
        let cut = clip_cut(r(10.0, 95.0, 50.0, 12.0), r(0.0, 0.0, 100.0, 100.0)).unwrap();
        assert!(cut.bottom && cut.vertical_only());
    }

    #[test]
    fn a_text_entirely_hidden_is_culled_not_cut() {
        assert_eq!(clip_cut(r(200.0, 10.0, 50.0, 12.0), r(0.0, 0.0, 100.0, 100.0)), None);
    }

    #[test]
    fn overlap_needs_more_than_touching() {
        assert!(overlap(r(0.0, 0.0, 40.0, 12.0), r(30.0, 4.0, 40.0, 12.0)));
        // Rows that touch, or overlap by a pixel, are not overlapping texts.
        assert!(!overlap(r(0.0, 0.0, 40.0, 12.0), r(0.0, 12.0, 40.0, 12.0)));
        assert!(!overlap(r(0.0, 0.0, 40.0, 12.0), r(0.0, 11.0, 40.0, 12.0)));
        assert!(!overlap(r(0.0, 0.0, 40.0, 12.0), r(39.0, 0.0, 40.0, 12.0)));
    }

    #[test]
    fn leaving_the_window() {
        assert!(!leaves(r(10.0, 10.0, 100.0, 20.0), SCREEN));
        assert!(!leaves(r(0.0, 0.0, 1600.0, 900.0), SCREEN), "a full-window panel stays inside");
        assert!(leaves(r(1550.0, 10.0, 100.0, 20.0), SCREEN));
        assert!(leaves(r(10.0, -15.0, 100.0, 20.0), SCREEN));
        assert!(!leaves(r(1700.0, 10.0, 100.0, 20.0), SCREEN), "entirely outside: not painted");
        // Leaving the window below, but cut first by an inner clip (a scroll area): not the window.
        assert!(!cut_by_window(r(10.0, 893.0, 80.0, 12.0), r(0.0, 100.0, 300.0, 795.0), SCREEN));
        assert!(cut_by_window(r(10.0, 893.0, 80.0, 12.0), r(0.0, 100.0, 300.0, 800.0), SCREEN));
    }

    #[test]
    fn detect_reports_cut_overlapping_and_offscreen_texts() {
        let panel = r(0.0, 0.0, 300.0, 900.0);
        let items = vec![
            text("Rogné à droite", 1, r(250.0, 10.0, 80.0, 12.0), panel, 0),
            text("Ligne de défilement", 2, r(10.0, 893.0, 80.0, 12.0), r(0.0, 100.0, 300.0, 795.0), 0),
            text("Premier", 3, r(10.0, 40.0, 60.0, 12.0), panel, 0),
            text("Second", 4, r(30.0, 44.0, 60.0, 12.0), panel, 0),
            // Same place, other layer (a popup above): not an overlap.
            text("Infobulle", 5, r(10.0, 40.0, 60.0, 12.0), SCREEN, 1),
            text("Hors fenêtre", 6, r(1570.0, 300.0, 80.0, 12.0), SCREEN, 0),
            Painted { text: None, group: 7, rect: r(1500.0, 500.0, 200.0, 100.0), clip: SCREEN, layer: "L2".into(), order: 2, canvas: false, elided: false },
            Painted { text: None, group: 8, rect: r(1550.0, 620.0, 200.0, 100.0), clip: SCREEN, layer: "L2".into(), order: 2, canvas: false, elided: false },
        ];
        let d = detect(&items, SCREEN, None);
        let kinds: Vec<(&str, &str, Option<&str>)> = d.iter().map(|d| (d.kind, d.text.as_str(), d.mark)).collect();
        assert!(kinds.contains(&("clipped", "Rogné à droite", None)), "{kinds:?}");
        assert!(kinds.contains(&("clipped", "Ligne de défilement", Some("scroll?"))), "{kinds:?}");
        assert!(kinds.contains(&("offscreen", "Hors fenêtre", None)), "{kinds:?}");
        let overlaps: Vec<_> = d.iter().filter(|d| d.kind == "overlap").collect();
        assert_eq!(overlaps.len(), 1, "{kinds:?}");
        assert_eq!(overlaps[0].other.as_deref(), Some("Second"));
        // The two rectangles leaving the window on layer L2 give one defect, their union.
        let shapes: Vec<_> = d.iter().filter(|d| d.kind == "offscreen" && d.text.is_empty()).collect();
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes[0].rect, r(1500.0, 500.0, 250.0, 220.0));
    }

    #[test]
    fn rows_of_one_text_and_doubled_texts_are_not_overlaps() {
        let items = vec![
            text("Deux lignes", 1, r(10.0, 10.0, 60.0, 14.0), SCREEN, 0),
            text("Deux lignes", 1, r(10.0, 20.0, 60.0, 14.0), SCREEN, 0),
            text("Ombre", 2, r(100.0, 10.0, 60.0, 14.0), SCREEN, 0),
            text("Ombre", 3, r(101.0, 11.0, 60.0, 14.0), SCREEN, 0),
        ];
        assert!(detect(&items, SCREEN, None).is_empty());
    }

    #[test]
    fn canvas_cuts_are_marked_but_canvas_overlaps_count() {
        let mut p = text("Nœud", 1, r(-20.0, 10.0, 60.0, 14.0), r(0.0, 0.0, 800.0, 600.0), 0);
        p.canvas = true;
        let d = detect(&[p], SCREEN, None);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].mark, Some("canvas"));
        let mut a = text("entrée", 1, r(100.0, 100.0, 60.0, 12.0), SCREEN, 0);
        let mut b = text("GPU 0.2 ms", 2, r(120.0, 104.0, 60.0, 12.0), SCREEN, 0);
        a.canvas = true;
        b.canvas = true;
        let d = detect(&[a, b], SCREEN, None);
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].kind, d[0].mark), ("overlap", None));
    }

    const CANVAS: Rect = Rect { min: egui::pos2(240.0, 150.0), max: egui::pos2(1290.0, 860.0) };

    #[test]
    fn a_note_cut_by_the_canvas_edge_is_marked_canvas() {
        // A note across the right edge of the editor: its clip is its box cut by the canvas.
        let note = text("Ouvrez la Sortie 1", 1, r(1038.0, 454.0, 520.0, 14.0), r(1030.0, 444.0, 259.5, 64.0), 3);
        let d = detect(&[note], SCREEN, Some(CANVAS));
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].kind, d[0].mark), ("clipped", Some("canvas")));
    }

    #[test]
    fn a_note_text_cut_by_its_own_box_stays_a_defect() {
        // The same note well inside the canvas: its own box cuts the text, which is a defect.
        let note = text("Ouvrez la Sortie 1", 1, r(538.0, 454.0, 520.0, 14.0), r(530.0, 444.0, 260.0, 64.0), 3);
        let d = detect(&[note.clone()], SCREEN, Some(CANVAS));
        assert_eq!(d.len(), 1);
        assert_eq!((d[0].kind, d[0].mark), ("clipped", None));
        // Its box reaching the canvas edge on one side does not excuse a cut on another side.
        assert!(!cut_by_canvas(Cut { right: true, ..Cut::default() }, r(1030.0, 444.0, 200.0, 64.0), CANVAS));
        assert!(!cut_by_canvas(Cut { bottom: true, ..Cut::default() }, r(1030.0, 444.0, 260.0, 64.0), CANVAS));
        // Without an editor shown, nothing is excused.
        let d = detect(&[note], SCREEN, None);
        assert_eq!(d[0].mark, None);
    }

    #[test]
    fn the_detector_needs_the_test_variables() {
        assert!(Detector::from(None, Some("p.json".into())).is_none());
        assert!(Detector::from(Some("1"), None).is_none());
        let d = Detector::from(Some("1"), Some("/t/positions.json".into())).unwrap();
        assert_eq!(d.defects, PathBuf::from("/t/positions.defects.json"));
        assert_eq!(d.texts, PathBuf::from("/t/positions.texts.json"));
    }
}
