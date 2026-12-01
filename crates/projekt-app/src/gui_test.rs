//! Test helpers of the visual bench (`scripts/gui-test.sh`).
//!
//! Inactive unless `PROJEKT_GUI_TEST=1`: without this variable, [`Positions::from_env`] returns
//! `None` and the editor writes nothing more than before.
//!
//! With `PROJEKT_GUI_TEST_POSITIONS=<file>`, the editor writes as JSON, on each frame where they
//! change, the editor area and the on-screen position of the headers of the nodes of the
//! displayed level. A scenario can thus find a node by its name and double-click its header.
//! Coordinates are in egui points, relative to the window; `scale` gives the pixels per point.

use std::path::{Path, PathBuf};

use egui::Rect;
use projekt_graph::NodeId;
use serde_json::{Value, json};

pub const ENABLE_VAR: &str = "PROJEKT_GUI_TEST";
pub const POSITIONS_VAR: &str = "PROJEKT_GUI_TEST_POSITIONS";

/// Variable that enables the per-frame cost measurement (`PROJEKT_PROFILE=1`, or `gpu`): one line
/// per second on the error output, see docs/gui-test.md.
pub const PROFILE_VAR: &str = "PROJEKT_PROFILE";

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
}
