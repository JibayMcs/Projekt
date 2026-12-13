//! Open project: graph history, *.projekt file, autosave.

use std::path::{Path, PathBuf};

use projekt_graph::{Graph, History};
use projekt_i18n::t;

/// Example project, loaded on first launch.
pub const DEMO: &str = include_str!("../../../examples/v3/demo.projekt");

pub struct Project {
    pub history: History,
    pub path: Option<PathBuf>,
    /// Graph as saved (or opened): reference for [`Project::modified`].
    saved: Graph,
    revision_saved: u64,
    revision_auto: u64,
}

impl Project {
    pub fn from_graph(graph: Graph, path: Option<PathBuf>) -> Self {
        let r = graph.revision();
        Self { saved: graph.clone(), history: History::new(graph), path, revision_saved: r, revision_auto: r }
    }

    pub fn empty() -> Self {
        Self::from_graph(Graph::new(), None)
    }

    pub fn demo() -> Self {
        Self::from_graph(Graph::from_json(DEMO).expect("the example project is valid"), None)
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| t!("io.read", path = path.display(), error = e))?;
        let g = Graph::from_json(&text).map_err(|e| format!("{} : {e}", path.display()))?;
        Ok(Self::from_graph(g, Some(path.to_path_buf())))
    }

    /// Opens `path`. If it does not exist yet, creates the empty project at that path and writes
    /// it right away: the file opened as an argument exists from launch, and autosave
    /// maintains it afterwards.
    pub fn open_or_create(path: &Path) -> Result<Self, String> {
        if path.exists() {
            return Self::open(path);
        }
        let mut p = Self::empty();
        p.save_under(path)?;
        Ok(p)
    }

    pub fn save_under(&mut self, path: &Path) -> Result<(), String> {
        write(path, &self.history.graph().to_json())?;
        self.path = Some(path.to_path_buf());
        self.saved = self.history.graph().clone();
        self.revision_saved = self.saved.revision();
        Ok(())
    }

    /// Modified since the last save? Compared on content (nodes, links, notes and frames,
    /// control panels, presets and cues): undoing back to the saved state makes a project
    /// unmodified. The revision is only a shortcut (same revision, same content).
    pub fn modified(&self) -> bool {
        let g = self.history.graph();
        g.revision() != self.revision_saved
            && !(g.nodes().eq(self.saved.nodes())
                && g.links().eq(self.saved.links())
                && g.comments().eq(self.saved.comments())
                && g.panels() == self.saved.panels()
                && g.show() == self.saved.show()
                && g.resolution() == self.saved.resolution()
                && g.ableton() == self.saved.ableton())
    }

    pub fn needs_autosave(&self) -> bool {
        self.history.graph().revision() != self.revision_auto
    }

    /// Autosave: only writes the session copy (never the user's file, which is only written by
    /// Ctrl+S, `save_project` or the initial creation), then remembers the path for the next
    /// launch.
    pub fn write_autosave(&mut self, config: &Configuration) -> Result<(), String> {
        write(&config.autosave(), &self.history.graph().to_json())?;
        config.remember_path(self.path.as_deref());
        self.revision_auto = self.history.graph().revision();
        Ok(())
    }
}

/// Saves the current document, to `path` if given, otherwise to its own file, and the main
/// project if it was modified while a scene is loaded. Returns the file written.
pub fn save_document(current: &mut Project, main: &mut Option<Project>, path: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = main.as_mut().filter(|p| p.modified())
        && let Some(c) = p.path.clone()
    {
        p.save_under(&c)?;
    }
    let target = path
        .map(Path::to_path_buf)
        .or_else(|| current.path.clone())
        .ok_or_else(|| t!("project.error.no_file"))?;
    current.save_under(&target)?;
    Ok(target)
}

/// Loads a scene in place of the current document. The main project (path, scene table, slot
/// names, autosave) is set aside in `principal` on the first load and stays there on later
/// ones: the scene does not replace it. The current document becomes the scene's file, and its
/// edits are saved to that file.
pub fn put_scene(current: &mut Project, main: &mut Option<Project>, graph: Graph, path: PathBuf) {
    let put_aside = match main.take() {
        Some(p) => p,
        None => std::mem::replace(current, Project::empty()),
    };
    *main = Some(put_aside);
    *current = Project::from_graph(graph, Some(path));
}

fn write(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| t!("io.create", path = parent.display(), error = e))?;
    }
    // Atomic write: a crash never leaves a truncated file.
    let tmp = path.with_extension("projekt.tmp");
    std::fs::write(&tmp, content).map_err(|e| t!("io.write", path = tmp.display(), error = e))?;
    std::fs::rename(&tmp, path).map_err(|e| t!("io.write", path = path.display(), error = e))
}

/// Projekt configuration folder.
pub struct Configuration {
    folder: PathBuf,
}

impl Configuration {
    pub fn standard() -> Self {
        Self { folder: dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("projekt") }
    }

    pub fn at(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Configuration folder (update preferences, session, library...).
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Local component library (`*.projekt-comp` files).
    pub fn components(&self) -> PathBuf {
        self.folder.join("components")
    }

    pub fn autosave(&self) -> PathBuf {
        self.folder.join("autosave.projekt")
    }

    fn file_path(&self) -> PathBuf {
        self.folder.join("path.txt")
    }

    /// Remembered preview mode (raw file content, to be validated by the caller).
    pub fn mode_preview(&self) -> Option<String> {
        std::fs::read_to_string(self.folder.join("preview.txt")).ok()
    }

    /// Remembered interface layout (panel widths...), default on first launch.
    pub fn layout(&self) -> crate::layout::Layout {
        std::fs::read_to_string(self.folder.join("layout.txt"))
            .map(|t| crate::layout::Layout::from_text(&t))
            .unwrap_or_default()
    }

    pub fn remember_layout(
        &self,
        m: &crate::layout::Layout,
    ) -> Result<(), String> {
        write(&self.folder.join("layout.txt"), &m.to_text())
    }

    pub fn remember_mode_preview(&self, name: &str) -> Result<(), String> {
        write(&self.folder.join("preview.txt"), name)
    }

    /// Remembered frame rate limit; the default on first launch or if the value is unknown.
    pub fn limit_frame_rate(&self) -> crate::frame_rate::FrameLimit {
        std::fs::read_to_string(self.folder.join("frame_rate.txt"))
            .ok()
            .and_then(|t| crate::frame_rate::FrameLimit::from_key(&t))
            .unwrap_or_default()
    }

    pub fn remember_limit_frame_rate(&self, limit: crate::frame_rate::FrameLimit) -> Result<(), String> {
        write(&self.folder.join("frame_rate.txt"), limit.key())
    }

    /// State of the performance view (preferences, see `crate::performance_view::store`).
    pub fn performance_view(&self) -> crate::performance_view::store::Stored {
        std::fs::read_to_string(self.folder.join("performance_view.txt")).map(|t| crate::performance_view::store::Stored::from_text(&t)).unwrap_or_default()
    }

    pub fn remember_performance_view(&self, state: &crate::performance_view::store::Stored) -> Result<(), String> {
        write(&self.folder.join("performance_view.txt"), &state.to_text())
    }

    /// Recent projects, most recent first (empty on first launch).
    pub fn recent(&self) -> crate::recent::Recent {
        std::fs::read_to_string(self.folder.join("recent.txt")).map(|t| crate::recent::Recent::from_text(&t)).unwrap_or_default()
    }

    pub fn remember_recent(&self, recent: &crate::recent::Recent) -> Result<(), String> {
        write(&self.folder.join("recent.txt"), &recent.to_text())
    }

    fn remember_path(&self, path: Option<&Path>) {
        let f = self.file_path();
        match path {
            Some(c) => {
                let _ = std::fs::write(f, c.to_string_lossy().as_bytes());
            }
            None => {
                let _ = std::fs::remove_file(f);
            }
        }
    }

    /// Reloads the autosave; failing that (first launch), the example. An unreadable
    /// autosave (format from another version, damaged file) is not overwritten: it is renamed
    /// to `autosave.invalid-<timestamp>.projekt`, the example is loaded, and the returned
    /// message is to be shown in the status bar.
    pub fn load_session(&self) -> (Project, Option<String>) {
        let autosave = self.autosave();
        let error = match std::fs::read_to_string(&autosave) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Project::demo(), None),
            Err(e) => e.to_string(),
            Ok(text) => match Graph::from_json(&text) {
                Ok(g) => {
                    let path = std::fs::read_to_string(self.file_path()).ok().map(PathBuf::from);
                    return (Project::from_graph(g, path), None);
                }
                Err(e) => e.to_string(),
            },
        };
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let copy = self.folder.join(format!("autosave.invalid-{timestamp}.projekt"));
        let message = match std::fs::rename(&autosave, &copy) {
            Ok(()) => t!("project.session.set_aside", error = error, path = copy.display()),
            Err(e) => t!("project.session.set_aside_failed", error = error, cause = e),
        };
        (Project::demo(), Some(message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::master::Remote;
    use projekt_graph::{Ableton, Command, History, ParamValue};
    use projekt_link::Control;
    use std::collections::BTreeMap;

    fn temp_folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn demo_is_valid_and_complete() {
        let p = Project::demo();
        let g = p.history.graph();
        let kinds: Vec<&str> = g.nodes().map(|n| n.kind.as_str()).collect();
        for k in ["texture.noise", "texture.shader", "texture.mix", "output.screen"] {
            assert!(kinds.contains(&k), "{k} missing");
        }
        assert_eq!(g.links().count(), 4);
    }

    #[test]
    fn save_then_open_gives_back_the_same_graph() {
        let d = temp_folder("file");
        let path = d.join("a.projekt");
        let mut p = Project::demo();
        let n = p.history.graph().nodes().find(|n| n.kind == "texture.mix").unwrap().id;
        p.history.apply(Command::SetParam { node: n, param: "factor".into(), value: ParamValue::Float(0.25) }).unwrap();
        assert!(p.modified());
        p.save_under(&path).unwrap();
        assert!(!p.modified());
        let q = Project::open(&path).unwrap();
        assert_eq!(q.history.graph(), p.history.graph());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn missing_launch_path_is_created_once_without_autosave_write() {
        let d = temp_folder("new-path");
        let path = d.join("sub").join("new.projekt");
        let c = Configuration::at(d.join("config"));
        let mut p = Project::open_or_create(&path).unwrap();
        assert!(path.exists(), "the file exists from launch");
        assert_eq!(p.path.as_deref(), Some(path.as_path()));
        assert!(!p.modified());
        let created = std::fs::read_to_string(&path).unwrap();
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [1.0, 2.0], name: None }).unwrap();
        assert!(p.needs_autosave());
        p.write_autosave(&c).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), created, "autosave does not touch the user's file");
        assert!(c.autosave().exists(), "the session copy is written");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn autosave_never_modifies_the_open_file() {
        let d = temp_folder("autosave-open-file");
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("a.projekt");
        let original = Project::demo().history.graph().to_json();
        std::fs::write(&path, &original).unwrap();
        let c = Configuration::at(d.join("config"));
        let mut p = Project::open(&path).unwrap();
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [1.0, 2.0], name: None }).unwrap();
        p.write_autosave(&c).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original, "the user's file is intact");
        assert!(p.modified(), "the change stays unsaved");
        let (session, _) = c.load_session();
        assert_eq!(session.history.graph(), p.history.graph(), "the session keeps the change");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn ctrl_s_and_save_project_write_the_open_file() {
        let d = temp_folder("ctrl-s");
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("a.projekt");
        std::fs::write(&path, "old content").unwrap();
        let mut current = Project::from_graph(Project::demo().history.graph().clone(), Some(path.clone()));
        current.history.apply(Command::AddNode { kind: "texture.color".into(), position: [1.0, 2.0], name: None }).unwrap();
        let mut main = None;
        save_document(&mut current, &mut main, None).unwrap();
        assert_eq!(Project::open(&path).unwrap().history.graph(), current.history.graph());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn save_document_writes_the_given_path_or_the_project_one() {
        let d = temp_folder("save-document");
        let mut current = Project::empty();
        let mut main = None;
        assert!(save_document(&mut current, &mut main, None).is_err(), "without a file, a path is required");
        let a = d.join("a.projekt");
        assert_eq!(save_document(&mut current, &mut main, Some(&a)).unwrap(), a);
        assert_eq!(current.path.as_deref(), Some(a.as_path()));
        assert!(a.exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn session_is_reloaded_and_the_demo_serves_on_first_launch() {
        let d = temp_folder("session");
        let c = Configuration::at(d.clone());
        let (mut p, warning) = c.load_session();
        assert!(warning.is_none());
        assert!(p.path.is_none());
        let id = p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [1.0, 2.0], name: None }).unwrap();
        assert!(p.needs_autosave());
        p.write_autosave(&c).unwrap();
        assert!(!p.needs_autosave());
        let (q, warning) = c.load_session();
        assert!(warning.is_none());
        assert!(q.history.graph().node(id.created.unwrap()).is_some());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn unreadable_session_is_set_aside_and_reported() {
        let d = temp_folder("unreadable-session");
        std::fs::create_dir_all(&d).unwrap();
        let c = Configuration::at(d.clone());
        std::fs::write(c.autosave(), "{ format from another version").unwrap();
        let (p, warning) = c.load_session();
        assert!(warning.unwrap().contains("illisible"));
        assert_eq!(p.history.graph(), Project::demo().history.graph());
        assert!(!c.autosave().exists());
        let copies: Vec<String> = std::fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("autosave.invalid-"))
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(std::fs::read_to_string(d.join(&copies[0])).unwrap(), "{ format from another version");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn undoing_back_to_the_saved_state_makes_it_unmodified() {
        let d = temp_folder("modified");
        let path = d.join("a.projekt");
        let mut p = Project::demo();
        p.save_under(&path).unwrap();
        assert!(!p.modified());
        let n = p.history.graph().nodes().find(|n| n.kind == "texture.mix").unwrap().id;
        p.history.apply(Command::SetParam { node: n, param: "factor".into(), value: ParamValue::Float(0.25) }).unwrap();
        assert!(p.modified());
        p.history.undo().unwrap();
        assert!(!p.modified());
        // An undone add leaves the id counter advanced, but the content is the same.
        p.history.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
        assert!(p.modified());
        p.history.undo().unwrap();
        assert!(!p.modified());
        p.history.redo().unwrap();
        assert!(p.modified());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn project_resolution_counts_as_a_modification() {
        let mut p = Project::demo();
        // The demo, saved before the setting, keeps the resolution it was designed with.
        assert_eq!(p.history.graph().resolution(), projekt_graph::resolution::LEGACY_RESOLUTION);
        assert_eq!(Project::empty().history.graph().resolution(), projekt_graph::resolution::DEFAULT_PROJECT_RESOLUTION);
        assert!(!p.modified());
        p.history.apply(Command::SetResolution { resolution: [1920, 1080] }).unwrap();
        assert!(p.modified());
        p.history.undo().unwrap();
        assert!(!p.modified());
    }

    #[test]
    fn ableton_settings_are_saved_and_old_files_load() {
        let d = temp_folder("ableton");
        let path = d.join("a.projekt");
        // A file from before the Ableton settings (no `ableton` field) loads as is.
        let old = Project::demo();
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(&path, old.history.graph().to_json()).unwrap();
        let mut p = Project::open(&path).unwrap();
        assert!(p.history.graph().ableton().is_empty());
        assert!(!p.modified());

        let settings = projekt_graph::Ableton {
            scenes: vec!["intro.projekt".into(), "drop.projekt".into()],
            slot_names: [(1, "Kick".to_string())].into_iter().collect(),
        };
        p.history.apply(Command::SetAbleton { ableton: settings.clone() }).unwrap();
        assert!(p.modified(), "an Ableton setting is a modification");
        p.save_under(&path).unwrap();
        assert!(!p.modified());
        let q = Project::open(&path).unwrap();
        assert_eq!(q.history.graph().ableton(), &settings);
        assert_eq!(q.history.graph().ableton().scene(2), Some("drop.projekt"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn invalid_file_is_rejected() {
        let d = temp_folder("invalid");
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("x.projekt");
        std::fs::write(&f, "not json").unwrap();
        assert!(Project::open(&f).is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    /// Graph whose main project scene table is `scenes`.
    fn main_graph(scenes: &[&str]) -> Graph {
        let table = Ableton {
            scenes: scenes.iter().map(|s| s.to_string()).collect(),
            slot_names: BTreeMap::from([(1, "Kick".to_string())]),
        };
        let mut h = History::new(Graph::new());
        h.apply(Command::SetAbleton { ableton: table }).unwrap();
        h.graph().clone()
    }

    fn scene_empty() -> Graph {
        Graph::new()
    }

    #[test]
    fn two_scene_loads_keep_the_main_project() {
        let folder = PathBuf::from("/project");
        let mut current = Project::from_graph(main_graph(&["scenes/intro.projekt", "scenes/drop.projekt"]), Some(folder.join("main.projekt")));
        let mut main = None;

        put_scene(&mut current, &mut main, scene_empty(), folder.join("scenes/intro.projekt"));
        assert_eq!(current.path, Some(folder.join("scenes/intro.projekt")));
        let p = main.as_ref().expect("main project set aside");
        assert_eq!(p.path, Some(folder.join("main.projekt")));
        assert_eq!(p.history.graph().ableton().scenes.len(), 2);

        // Second load: the main project's table and path are those of the first.
        put_scene(&mut current, &mut main, scene_empty(), folder.join("scenes/drop.projekt"));
        assert_eq!(current.path, Some(folder.join("scenes/drop.projekt")));
        let p = main.as_ref().unwrap();
        assert_eq!(p.path, Some(folder.join("main.projekt")));
        assert_eq!(p.history.graph().ableton().scenes, ["scenes/intro.projekt", "scenes/drop.projekt"]);
        assert_eq!(p.history.graph().ableton().slot_names.get(&1).map(String::as_str), Some("Kick"));
        assert!(!p.modified(), "the main project was not touched by the loads");

        // The Master's « scene » command stays valid after two loads.
        let mut remote = Remote::default();
        let effect = remote.process(
            Control::Scene(2),
            p.history.graph().ableton(),
            p.path.as_deref().and_then(Path::parent),
            false,
        );
        assert_eq!(effect, Some(crate::master::Effect::Scene { number: 2, path: folder.join("scenes/drop.projekt") }));
    }

    #[test]
    fn edits_during_a_scene_go_into_the_scene() {
        let folder = PathBuf::from("/project");
        let mut current = Project::from_graph(main_graph(&["scenes/intro.projekt"]), Some(folder.join("main.projekt")));
        let mut main = None;
        put_scene(&mut current, &mut main, scene_empty(), folder.join("scenes/intro.projekt"));

        current
            .history
            .apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None })
            .unwrap();
        assert!(current.modified(), "the edit is in the scene");
        assert!(!main.as_ref().unwrap().modified(), "not in the main project");
        assert_eq!(current.path, Some(folder.join("scenes/intro.projekt")), "saving writes the scene");
    }

    #[test]
    fn added_note_makes_the_project_modified() {
        use projekt_graph::{Comment, CommentKind};
        let mut p = Project::empty();
        assert!(!p.modified());
        p.history.apply(Command::AddComment { comment: Comment::new(CommentKind::Note, [0.0, 0.0], [200.0, 80.0]) }).unwrap();
        assert!(p.modified(), "a note added must ask before being discarded");
        p.history.undo().unwrap();
        assert!(!p.modified(), "undoing back to the saved state");
    }

    #[test]
    fn edited_frame_makes_the_project_modified() {
        use projekt_graph::{Comment, CommentKind};
        let d = temp_folder("frame");
        let path = d.join("a.projekt");
        let mut p = Project::empty();
        p.history.apply(Command::AddComment { comment: Comment::new(CommentKind::Frame, [0.0, 0.0], [400.0, 300.0]) }).unwrap();
        p.save_under(&path).unwrap();
        assert!(!p.modified());
        let mut c = p.history.graph().comments().next().unwrap().clone();
        c.title = "Intro".into();
        p.history.apply(Command::UpdateComment { comment: c }).unwrap();
        assert!(p.modified(), "a renamed frame");
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn added_panel_makes_the_project_modified() {
        let mut p = Project::empty();
        p.history.apply(Command::AddPanel { panel: projekt_graph::Panel::new("Live", 4) }).unwrap();
        assert!(p.modified(), "a control panel added");
    }
}
