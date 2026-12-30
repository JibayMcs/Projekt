//! "Calculer la profondeur" window, opened from a video or image node: agreement to the download
//! of the model ([`crate::depth_files`]), settings, then the computation ([`crate::depth`]) in a
//! background thread. The window only reads what the threads share, the render never waits. At the
//! end it offers to add a node that reads the result, in step with the source.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use projekt_engine::depth_model::{Accelerator, DEFAULT_SHORT_SIDE, SHORT_SIDES};
use projekt_graph::{Command, Graph, NodeId, ParamValue};
use projekt_i18n::t;

use crate::depth::{self, DepthJob, DepthReport, Failure, MAX_SMOOTHING, Progress, Stage};
use crate::depth_files::{self, Package, Store, megabytes};
use crate::file_dialogs::{self, Outcome, Pending, Request};
use crate::theme;

/// Longest wait, when the application closes, for a computation to stop and clean up.
const CLOSE: Duration = Duration::from_secs(8);
/// `time_mode` of `texture.video`: its own clock, or the time of the project.
const FREE: i32 = 0;
const SYNCED: i32 = 1;

/// Nodes the window opens from.
pub fn has_button(kind: &str, param: &str) -> bool {
    matches!(kind, "texture.video" | "texture.image") && param == "file"
}

/// True if `error`, the error of a depth node, is the one of a model that is not installed
/// (`LoadError::Missing`, given by [`depth::register_provider`]): the only one the install button
/// answers. A missing input, a refused graphics card or a timeout are not.
pub fn is_missing_error(error: &str) -> bool {
    // The message is the catalog text with the detail of the missing files after it.
    let prefix = t!("node.texture.depth_estimate.error.missing", detail = "");
    error.starts_with(prefix.trim_end())
}

/// A background thread: how to stop it, what it says, what it gives.
struct Task<P, R> {
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<P>>,
    result: Receiver<R>,
}

impl<P: Default + Clone + Send + 'static, R: Send + 'static> Task<P, R> {
    fn spawn(name: &str, work: impl FnOnce(&AtomicBool, &mut dyn FnMut(P)) -> R + Send + 'static) -> Result<Self, String> {
        let (cancel, progress) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(P::default())));
        let (tx, result) = channel();
        let (c, p) = (cancel.clone(), progress.clone());
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let _ = tx.send(work(&c, &mut |q| *p.lock().unwrap_or_else(|e| e.into_inner()) = q));
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { cancel, progress, result })
    }

    fn progress(&self) -> P {
        self.progress.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// `Some(None)`: the thread is gone without an answer.
    fn poll(&self) -> Option<Option<R>> {
        match self.result.try_recv() {
            Ok(r) => Some(Some(r)),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }
}

/// Node the depth is computed for.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub node: NodeId,
    pub name: String,
    /// Value of its `file` parameter.
    pub text: String,
    /// The file it designates.
    pub file: PathBuf,
}

/// What the window asks to the application.
#[derive(Default)]
pub struct Answer {
    pub notice: Option<String>,
    /// Add a node that reads this file, in step with the source.
    pub add: Option<(Source, PathBuf)>,
}

pub struct DepthWindow {
    pub open: bool,
    source: Option<Source>,
    output: String,
    short_side: u32,
    smoothing: f32,
    near_white: bool,
    cpu: bool,
    store: Result<Store, String>,
    /// Packages to install; `None`: not known yet.
    missing: Option<Vec<&'static Package>>,
    check: Option<Task<(), Vec<&'static Package>>>,
    install: Option<Task<(u64, u64), Result<(), String>>>,
    running: Option<Task<Progress, Result<DepthReport, Failure>>>,
    /// The browse button that opened the file explorer: the destination, or the local files.
    browse: Option<(bool, Pending)>,
    error: Option<String>,
    report: Option<DepthReport>,
    added: bool,
    /// Destination that exists, to confirm.
    conflict: Option<PathBuf>,
}

impl Default for DepthWindow {
    fn default() -> Self {
        Self {
            open: false,
            source: None,
            output: String::new(),
            short_side: DEFAULT_SHORT_SIDE,
            smoothing: 0.0,
            near_white: false,
            cpu: false,
            store: Err(String::new()),
            missing: None,
            check: None,
            install: None,
            running: None,
            browse: None,
            error: None,
            report: None,
            added: false,
            conflict: None,
        }
    }
}

/// A running computation is cancelled, and waited for a little: its temporary file goes, and the
/// model closes before the process does.
impl Drop for DepthWindow {
    fn drop(&mut self) {
        if let Some(t) = &self.install {
            t.stop();
        }
        if let Some(t) = &self.running {
            t.stop();
            let _ = t.result.recv_timeout(CLOSE);
        }
    }
}

impl DepthWindow {
    /// Opens the window to install the model only (node `texture.depth_estimate`). A computation
    /// under way stays the one shown.
    pub fn show_install(&mut self) {
        self.open = true;
        if self.running.is_some() {
            return;
        }
        self.source = None;
        self.report = None;
        self.error = None;
        self.conflict = None;
        if self.install.is_none() {
            self.store = Store::open();
            self.verify();
        }
    }

    /// Opens the window for `source`. A computation under way stays the one shown.
    pub fn show_for(&mut self, source: Source) {
        self.open = true;
        if self.running.is_some() {
            return;
        }
        if self.source.as_ref() != Some(&source) {
            self.output = depth::default_output(&source.file).display().to_string();
            self.report = None;
            self.source = Some(source);
        }
        self.error = None;
        self.conflict = None;
        if self.install.is_none() {
            self.store = Store::open();
            self.verify();
        }
    }

    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    /// Checks the files (a tenth of a second or more: in the background).
    fn verify(&mut self) {
        self.missing = None;
        let Ok(store) = self.store.clone() else { return };
        match Task::spawn("projekt-depth-check", move |_, _| store.missing()) {
            Ok(t) => self.check = Some(t),
            Err(e) => self.error = Some(e),
        }
    }

    /// Starts the installation: from `local`, or by a download. The latter is the agreement of the
    /// user: only called by its button.
    fn install(&mut self, local: Option<PathBuf>) {
        let Ok(store) = self.store.clone() else { return };
        self.error = None;
        let task = Task::spawn("projekt-depth-files", move |cancel, progress| match local {
            Some(path) => store.import(&path, cancel),
            None => store.download(&depth_files::fetch, cancel, &mut |n, total| progress((n, total))),
        });
        match task {
            Ok(t) => self.install = Some(t),
            Err(e) => self.error = Some(e),
        }
    }

    fn job(&self, replace: bool) -> Option<DepthJob> {
        Some(DepthJob {
            input: self.source.as_ref()?.file.clone(),
            output: PathBuf::from(self.output.trim()),
            short_side: self.short_side,
            smoothing: self.smoothing,
            near_white: self.near_white,
            replace,
        })
    }

    /// "Calculate" button: starts, or first asks about the file that exists.
    fn request(&mut self) {
        let Some(job) = self.job(true) else { return };
        self.error = depth::check_output(&job).err();
        if self.error.is_some() {
            return;
        }
        if job.output.exists() {
            self.conflict = Some(job.output);
        } else {
            self.launch(false);
        }
    }

    fn launch(&mut self, replace: bool) {
        self.conflict = None;
        let (Some(job), Ok(store)) = (self.job(replace), self.store.clone()) else { return };
        let accelerator = if self.cpu { Accelerator::Cpu } else { Accelerator::Gpu };
        self.start(move |cancel, progress| depth::run(&job, &store, accelerator, cancel, progress));
    }

    fn start(&mut self, work: impl FnOnce(&AtomicBool, &mut dyn FnMut(Progress)) -> Result<DepthReport, Failure> + Send + 'static) {
        (self.error, self.report, self.added) = (None, None, false);
        match Task::spawn("projekt-depth-job", work) {
            Ok(t) => self.running = Some(t),
            Err(e) => self.error = Some(e),
        }
    }

    /// Takes what the threads finished. Returns the notification to show, if any.
    fn poll(&mut self) -> Option<String> {
        if let Some(r) = self.check.as_ref().and_then(Task::poll) {
            self.check = None;
            self.missing = r;
        }
        if let Some(r) = self.install.as_ref().and_then(Task::poll) {
            self.install = None;
            self.error = r.unwrap_or_else(|| Err(t!("export.error.stopped"))).err();
            self.verify();
        }
        if let Some(r) = self.running.as_ref().and_then(Task::poll) {
            self.running = None;
            match r.unwrap_or_else(|| Err(Failure::Other(t!("export.error.stopped")))) {
                Ok(r) => self.report = Some(r),
                Err(e) => {
                    self.error = Some(match &e {
                        Failure::Gpu(e) => format!("{e}\n{}", t!("depth.window.try_cpu")),
                        e => e.to_string(),
                    });
                }
            }
        }
        let outcome = self.browse.as_ref()?.1.poll()?;
        let (for_files, _) = self.browse.take()?;
        match outcome {
            Outcome::Chosen(p) if for_files => self.install(Some(p)),
            Outcome::Chosen(p) => self.output = p.display().to_string(),
            Outcome::Cancelled => {}
            Outcome::Unavailable => return Some(file_dialogs::unavailable_message()),
        }
        None
    }

    fn browse_output(&mut self) {
        let current = PathBuf::from(self.output.trim());
        let extension = current.extension().map_or("mov".into(), |e| e.to_string_lossy().into_owned());
        let mut request = Request::new(t!("depth.window.output")).directory(current.parent().filter(|p| p.is_dir()).map(Path::to_path_buf)).extension(extension);
        if let Some(name) = current.file_name() {
            request = request.file_name(name.to_string_lossy());
        }
        self.browse = Some((false, file_dialogs::save_file(request)));
    }

    /// Draws the window (when open).
    pub fn ui(&mut self, ctx: &egui::Context) -> Answer {
        let mut answer = Answer { notice: self.poll(), add: None };
        if !self.open {
            return answer;
        }
        if self.check.is_some() || self.install.is_some() || self.running.is_some() || self.browse.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let title = if self.source.is_some() { t!("depth.window.title") } else { t!("node.texture.depth_estimate.install.title") };
        let shown = theme::Floating::new("depth", title).show(ctx, |ui| {
            if let Some(s) = &self.source {
                let file = s.file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                ui.add(egui::Label::new(t!("depth.window.source", node = s.name, file = file)).wrap());
            }
            theme::window_note(ui, &t!("depth.relative"));
            ui.add_space(theme::SPACE_XS);
            match (&self.store, &self.missing) {
                (Err(e), _) => error(ui, e),
                (Ok(_), Some(m)) if m.is_empty() && self.source.is_none() => {
                    ui.add(egui::Label::new(egui::RichText::new(t!("node.texture.depth_estimate.install.done")).color(theme::OK)).wrap());
                }
                (Ok(_), Some(m)) if m.is_empty() => self.compute_ui(ui, &mut answer),
                (Ok(_), Some(_)) => self.files_ui(ui),
                (Ok(_), None) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(t!("depth.window.checking"));
                    });
                }
            }
        });
        // Closing the window stops nothing: the work goes on in the background.
        self.open = !shown.closed;
        answer
    }

    /// The model is not there: what would be downloaded, and the agreement.
    fn files_ui(&mut self, ui: &mut egui::Ui) {
        let missing = self.missing.clone().unwrap_or_default();
        ui.add(egui::Label::new(t!("depth.files.intro")).wrap());
        ui.add_space(theme::SPACE_XS);
        for p in &missing {
            ui.add(egui::Label::new(t!("depth.files.line", name = p.name, size = megabytes(p.size), host = p.host(), licence = p.licence)).wrap()).on_hover_text(p.url);
        }
        ui.add_space(theme::SPACE_XS);
        let total = megabytes(missing.iter().map(|p| p.size).sum());
        let folder = self.store.as_ref().map_or_else(|_| String::new(), |s| s.folder.display().to_string());
        theme::window_note(ui, &t!("depth.files.total", size = total, folder = folder));
        if let Some(task) = &self.install {
            let (done, total) = task.progress();
            ui.add_space(theme::SPACE_XS);
            let fraction = if total == 0 { 0.0 } else { done as f32 / total as f32 };
            let text = if total == 0 { t!("depth.window.checking") } else { t!("depth.files.progress", done = megabytes(done), total = megabytes(total)) };
            ui.add(egui::ProgressBar::new(fraction).text(text));
            let mut stop = false;
            theme::window_actions(ui, |ui| stop = ui.button(t!("export.window.cancel")).clicked());
            if stop {
                // A frozen connection may not answer: the thread is left behind, it writes nothing more.
                task.stop();
                self.install = None;
                self.verify();
            }
            return;
        }
        if let Some(e) = &self.error {
            error(ui, e);
        }
        let idle = self.browse.is_none();
        let (mut download, mut local) = (false, false);
        theme::window_actions(ui, |ui| {
            download = theme::button_primary(ui, idle, &t!("depth.files.download", size = total)).clicked();
            local = ui.add_enabled(idle, egui::Button::new(t!("depth.files.local"))).on_hover_text(t!("depth.files.local_tooltip")).clicked();
        });
        if download {
            self.install(None);
        }
        if local {
            self.browse = Some((true, file_dialogs::pick_folder(Request::new(t!("depth.files.local")))));
        }
    }

    fn compute_ui(&mut self, ui: &mut egui::Ui, answer: &mut Answer) {
        let busy = self.running.is_some() || self.conflict.is_some() || self.browse.is_some();
        ui.add_enabled_ui(!busy, |ui| self.settings_ui(ui));
        if let Some(task) = &self.running {
            let p = task.progress();
            ui.add_space(theme::SPACE_XS);
            if !p.accelerator.is_empty() {
                ui.label(t!("depth.accelerator", name = p.accelerator));
            }
            let fraction = if p.stage == Stage::Opening { 0.0 } else { p.frame as f32 / p.total.max(1) as f32 };
            ui.add(egui::ProgressBar::new(fraction).text(depth::progress_text(&p)));
            theme::window_actions(ui, |ui| {
                if ui.button(t!("export.window.cancel")).clicked() {
                    task.stop();
                }
            });
            return;
        }
        if let Some(path) = self.conflict.clone() {
            ui.add_space(theme::SPACE_XS);
            ui.add(egui::Label::new(egui::RichText::new(t!("export.window.replace_question", path = path.display())).color(theme::WARNING)).wrap());
            theme::window_actions(ui, |ui| {
                if theme::button_primary(ui, true, &t!("export.window.replace")).clicked() {
                    self.launch(true);
                } else if ui.button(t!("export.window.cancel")).clicked() {
                    self.conflict = None;
                }
            });
            return;
        }
        if let Some(e) = &self.error {
            error(ui, e);
        }
        if let Some(r) = &self.report {
            ui.add_space(theme::SPACE_XS);
            let text = t!("depth.window.done", path = r.path.display(), frames = r.frames, accelerator = r.accelerator);
            ui.add(egui::Label::new(egui::RichText::new(text).color(theme::OK)).wrap());
            theme::window_note(ui, &if self.added { t!("depth.window.added") } else { t!("depth.window.add_note") });
        }
        let ready = !self.output.trim().is_empty() && self.browse.is_none();
        let offer = self.report.as_ref().filter(|_| !self.added).map(|r| r.path.clone());
        theme::window_actions(ui, |ui| match offer {
            Some(path) => {
                if theme::button_primary(ui, true, &t!("depth.window.add")).clicked() {
                    answer.add = self.source.clone().map(|s| (s, path));
                }
                if ui.add_enabled(ready, egui::Button::new(t!("depth.window.again"))).clicked() {
                    self.request();
                }
            }
            None => {
                if theme::button_primary(ui, ready, &t!("depth.window.run")).clicked() {
                    self.request();
                }
            }
        });
    }

    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(t!("depth.window.output"));
        let mut browse = false;
        theme::path_field(ui, &mut self.output, Some(&mut browse));
        if browse {
            self.browse_output();
        }
        ui.add_space(theme::SPACE_XS);
        let video = self.source.as_ref().is_some_and(|s| !depth::is_picture(&s.file));
        egui::Grid::new("depth_settings").num_columns(2).spacing([theme::SPACE_L, theme::SPACE_S]).show(ui, |ui| {
            ui.label(t!("depth.window.size"));
            let label = |side: u32| match SHORT_SIDES.iter().position(|s| *s == side) {
                Some(0) => t!("depth.window.size_fast", side = side),
                Some(1) => t!("depth.window.size_default", side = side),
                _ => t!("depth.window.size_fine", side = side),
            };
            egui::ComboBox::from_id_salt("depth_size").width(theme::FIELD_CHOICE_WIDTH * 2.0).selected_text(label(self.short_side)).show_ui(ui, |ui| {
                for side in SHORT_SIDES {
                    ui.selectable_value(&mut self.short_side, side, label(side));
                }
            });
            ui.end_row();
            if let Some(source) = &self.source {
                ui.label("");
                let note = if depth::is_picture(&source.file) { t!("depth.window.size_note_picture") } else { t!("depth.window.size_note_video") };
                ui.weak(note);
                ui.end_row();
            }
            if video {
                ui.label(t!("depth.window.smoothing"));
                let off = t!("depth.window.smoothing_off");
                ui.add_sized(
                    egui::vec2(theme::FIELD_NUMBER_WIDTH, theme::CONTROL_HEIGHT),
                    egui::DragValue::new(&mut self.smoothing)
                        .range(0.0..=MAX_SMOOTHING)
                        .speed(0.01)
                        .custom_formatter(move |v, _| if v == 0.0 { off.clone() } else { format!("{v:.2}") }),
                )
                .on_hover_text(t!("depth.window.smoothing_tooltip"));
                ui.end_row();
            }
            ui.label(t!("depth.window.device"));
            let device = |cpu: bool| if cpu { t!("depth.window.device_cpu") } else { t!("depth.window.device_gpu") };
            egui::ComboBox::from_id_salt("depth_device").width(theme::FIELD_CHOICE_WIDTH * 2.0).selected_text(device(self.cpu)).show_ui(ui, |ui| {
                for cpu in [false, true] {
                    ui.selectable_value(&mut self.cpu, cpu, device(cpu));
                }
            });
            ui.end_row();
        });
        ui.checkbox(&mut self.near_white, t!("depth.window.near_white"));
        theme::window_note(ui, &t!("depth.window.near_white_note"));
        if self.smoothing > 0.0 && video {
            theme::window_note(ui, &t!("depth.window.smoothing_tooltip"));
        }
        if self.cpu {
            theme::window_note(ui, &t!("depth.cpu.slow"));
        }
    }

    /// The node offered at the end has been added.
    pub fn added(&mut self) {
        self.added = true;
    }
}

fn error(ui: &mut egui::Ui, text: &str) {
    ui.add_space(theme::SPACE_XS);
    ui.add(egui::Label::new(egui::RichText::new(text).color(theme::ERROR_TEXT)).wrap());
}

/// Adds a node that reads `result`, a copy of the source (speed, loop, framing, bindings...), in a
/// single undo step. A video on its own clock starts when it is loaded: two of them drift apart, so
/// both nodes are then set to the time of the project.
///
/// `file`: value of the `file` parameter of the new node.
pub fn command_reader(g: &Graph, source: &Source, file: String) -> Result<(Command, NodeId), String> {
    let gone = || t!("depth.error.source_changed", node = source.name);
    let origin = g.node(source.node).filter(|n| has_button(&n.kind, "file")).ok_or_else(gone)?;
    if origin.params.get("file") != Some(&ParamValue::Text(source.text.clone())) {
        return Err(gone());
    }
    let id = g.next_node_id();
    let mut node = origin.clone();
    node.id = id;
    node.name = t!("depth.reader.name", name = origin.name);
    node.position[1] += origin.size.map_or(0.0, |s| s[1]).max(94.5) + 220.0;
    node.exposed.clear();
    let mut cmds = Vec::new();
    for key in ["file", "acceleration", "motion_vectors"] {
        node.bindings.remove(key);
        node.expressions.remove(key);
    }
    node.params.insert("file".into(), ParamValue::Text(file));
    if origin.kind == "texture.video" {
        // ProRes: no accelerator decodes it, the search for one would be lost time.
        node.params.insert("acceleration".into(), ParamValue::Int(4));
        node.params.insert("motion_vectors".into(), ParamValue::Bool(false));
        let driven = origin.bindings.contains_key("time_mode") || origin.expressions.contains_key("time_mode");
        let free = !matches!(origin.params.get("time_mode"), Some(ParamValue::Int(m)) if *m != FREE);
        if free && !driven {
            node.params.insert("time_mode".into(), ParamValue::Int(SYNCED));
            cmds.push(Command::SetParam { node: origin.id, param: "time_mode".into(), value: ParamValue::Int(SYNCED) });
        }
    }
    cmds.push(Command::RestoreNode { node, links: vec![] });
    Ok((Command::Batch(cmds), id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::depth::tests::{fake, folder, job};
    use crate::sync::apply;
    use projekt_graph::History;

    fn history(kind: &str) -> (History, Source) {
        let mut h = History::new(Graph::new());
        let node = apply(&mut h, Command::AddNode { kind: kind.into(), position: [10.0, 20.0], name: None }, None).unwrap().unwrap();
        let set = |h: &mut History, param: &str, value: ParamValue| apply(h, Command::SetParam { node, param: param.into(), value }, None).unwrap();
        set(&mut h, "file", ParamValue::Text("clip.mp4".into()));
        if kind == "texture.video" {
            set(&mut h, "speed", ParamValue::Float(0.5));
        }
        let name = h.graph().node(node).unwrap().name.clone();
        (h, Source { node, name, text: "clip.mp4".into(), file: "/x/clip.mp4".into() })
    }

    #[test]
    fn only_the_missing_model_error_gets_the_install_button() {
        let missing = t!("node.texture.depth_estimate.error.missing", detail = "Modèle : fichier absent");
        assert!(is_missing_error(&missing));
        assert!(is_missing_error(&t!("node.texture.depth_estimate.error.missing", detail = "")));
        for other in [
            t!("engine.texture.image_input_unlinked"),
            t!("node.texture.depth_estimate.error.timeout"),
            t!("node.texture.depth_estimate.error.unavailable"),
            t!("engine.depth.error.gpu", error = "carte refusée"),
            String::new(),
        ] {
            assert!(!is_missing_error(&other), "{other}");
        }
    }

    #[test]
    fn the_reader_follows_its_source_in_one_undo_step() {
        let (mut h, s) = history("texture.video");
        let before = h.graph().clone();
        let (cmd, id) = command_reader(h.graph(), &s, "clip_depth.mov".into()).unwrap();
        apply(&mut h, cmd, None).unwrap();
        let (a, b) = (h.graph().node(s.node).unwrap().clone(), h.graph().node(id).unwrap().clone());
        assert_eq!(b.params["file"], ParamValue::Text("clip_depth.mov".into()));
        for key in ["speed", "loop", "offset", "time_mode", "playing", "fit"] {
            assert_eq!(a.params.get(key), b.params.get(key), "{key}");
        }
        assert_eq!(a.params["time_mode"], ParamValue::Int(SYNCED));
        assert_ne!((&a.name, a.position), (&b.name, b.position));
        h.undo().unwrap();
        assert!(h.graph().nodes().eq(before.nodes()), "one step");

        // Already in step: the source is not touched. Another file, or no node: refused.
        apply(&mut h, Command::SetParam { node: s.node, param: "time_mode".into(), value: ParamValue::Int(2) }, None).unwrap();
        let Command::Batch(cmds) = command_reader(h.graph(), &s, "d.mov".into()).unwrap().0 else { panic!() };
        assert_eq!(cmds.len(), 1);
        assert!(command_reader(h.graph(), &Source { text: "other.mp4".into(), ..s.clone() }, "d.mov".into()).is_err());
        assert!(command_reader(&Graph::new(), &s, "d.mov".into()).is_err());

        let (mut h, s) = history("texture.image");
        let (cmd, id) = command_reader(h.graph(), &s, "d.exr".into()).unwrap();
        apply(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().node(id).unwrap().kind, "texture.image");
    }

    #[test]
    fn an_existing_file_is_confirmed_and_the_result_is_offered() {
        let d = folder("window");
        let (input, output) = (d.join("a.png"), d.join("a_depth.exr"));
        image::RgbImage::from_fn(64, 64, |x, _| image::Rgb([x as u8 * 4; 3])).save(&input).unwrap();
        std::fs::write(&output, b"precious").unwrap();
        let mut w = DepthWindow::default();
        w.source = Some(Source { node: NodeId(1), name: "a".into(), text: "a.png".into(), file: input.clone() });
        w.output = output.display().to_string();
        w.request();
        assert_eq!((w.conflict.as_deref(), w.running()), (Some(output.as_path()), false));
        assert_eq!(std::fs::read(&output).unwrap(), b"precious");
        w.conflict = None;
        w.output = d.join("a.txt").display().to_string();
        w.request();
        assert!(w.error.is_some() && !w.running());

        let j = DepthJob { replace: true, ..job(input, output.clone()) };
        w.start(move |cancel, progress| depth::run_with(&j, &fake, cancel, progress));
        let start = std::time::Instant::now();
        while w.running() {
            assert!(start.elapsed() < Duration::from_secs(30));
            w.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(w.report.as_ref().map(|r| r.path.clone()), Some(output), "{:?}", w.error);
        // The graphics card refuses: the processor is offered, never chosen in silence.
        w.start(|_, _| Err(Failure::Gpu("no card".into())));
        while w.running() {
            w.poll();
        }
        assert!(w.error.as_ref().is_some_and(|e| e.contains("no card") && e.contains(&t!("depth.window.try_cpu"))) && !w.cpu);
        let _ = std::fs::remove_dir_all(&d);
    }
}
