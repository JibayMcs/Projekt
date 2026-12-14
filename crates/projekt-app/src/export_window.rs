//! "Exporter la vidéo…" window (File menu): the settings of [`crate::export::ExportJob`], then
//! the export in a background thread with its own windowless engine, a progress bar and a
//! cancel button. The live render is never slowed down by a wait: the window only reads the
//! progress shared by the thread. Also the record button of the `output.file` panel.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

use projekt_graph::{Graph, ParamValue};
use projekt_i18n::t;
use projekt_video::export::Codec;

use crate::export::{ExportJob, ExportReport, Progress};
use crate::file_dialogs::{self, Outcome, Pending, Request};
use crate::theme;

struct Running {
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<Progress>>,
    result: Receiver<Result<ExportReport, String>>,
}

/// State of the window.
pub struct ExportWindow {
    pub open: bool,
    output: String,
    duration: f64,
    fps: u32,
    width: u32,
    height: u32,
    start: f64,
    use_position: bool,
    position: f64,
    codec: Codec,
    bitrate: f32,
    running: Option<Running>,
    browse: Option<Pending>,
    outcome: Option<Result<ExportReport, String>>,
}

impl Default for ExportWindow {
    fn default() -> Self {
        Self {
            open: false,
            output: String::new(),
            duration: 10.0,
            fps: 60,
            width: 1920,
            height: 1080,
            start: 0.0,
            use_position: false,
            position: 0.0,
            codec: Codec::Auto,
            bitrate: 0.0,
            running: None,
            browse: None,
            outcome: None,
        }
    }
}

const SIZES: [(u32, u32); 4] = [(1280, 720), (1920, 1080), (2560, 1440), (3840, 2160)];

impl ExportWindow {
    /// Opens the window; the output defaults to `<project>.mp4` beside the project, the size to
    /// the project resolution.
    pub fn show_for(&mut self, project: Option<&Path>, resolution: (u32, u32)) {
        self.open = true;
        if self.running.is_none() {
            self.outcome = None;
        }
        if self.output.is_empty() {
            self.output = match project {
                Some(p) => p.with_extension("mp4").display().to_string(),
                None => dirs::video_dir().unwrap_or_default().join("projekt.mp4").display().to_string(),
            };
            (self.width, self.height) = resolution;
        }
    }

    /// True while an export runs (the UI keeps repainting for the progress bar).
    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    fn launch(&mut self, graph: &Graph, folder: Option<&Path>) {
        let job = ExportJob {
            output: PathBuf::from(self.output.trim()),
            duration: self.duration,
            fps: self.fps,
            width: self.width,
            height: self.height,
            start: (!self.use_position).then_some(self.start),
            position: self.use_position.then_some(self.position),
            codec: self.codec,
            bitrate: self.bitrate,
            simulation: Default::default(),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new(Progress { frame: 0, total: job.frames() }));
        let (tx, rx) = std::sync::mpsc::channel();
        let (graph, folder) = (graph.clone(), folder.map(Path::to_path_buf));
        let (c, p) = (cancel.clone(), progress.clone());
        let spawned = std::thread::Builder::new().name("projekt-export".into()).spawn(move || {
            let r = crate::export::run(&graph, folder.as_deref(), &job, &c, &mut |q| {
                *p.lock().unwrap_or_else(|e| e.into_inner()) = q;
            });
            let _ = tx.send(r);
        });
        match spawned {
            Ok(_) => self.running = Some(Running { cancel, progress, result: rx }),
            Err(e) => self.outcome = Some(Err(e.to_string())),
        }
    }

    /// Returns the notification to show, if any.
    fn poll(&mut self) -> Option<String> {
        if let Some(r) = &self.running {
            match r.result.try_recv() {
                Ok(outcome) => {
                    self.outcome = Some(outcome);
                    self.running = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.running = None,
            }
        }
        let outcome = self.browse.as_ref()?.poll()?;
        self.browse = None;
        match outcome {
            Outcome::Chosen(p) => {
                self.output = p.display().to_string();
                self.codec = Codec::for_path(&p);
                None
            }
            Outcome::Cancelled => None,
            Outcome::Unavailable => Some(file_dialogs::unavailable_message()),
        }
    }

    fn browse(&mut self) {
        if self.browse.is_some() {
            return;
        }
        let current = PathBuf::from(&self.output);
        let mut request = Request::new(t!("export.window.output")).directory(current.parent().filter(|p| p.is_dir()).map(Path::to_path_buf));
        if let Some(name) = current.file_name() {
            request = request.file_name(name.to_string_lossy());
        }
        self.browse = Some(file_dialogs::save_file(request));
    }

    /// Draws the window (when open). `graph` and `folder`: the project as it is in memory.
    /// Returns the notification to show, if any.
    pub fn ui(&mut self, ctx: &egui::Context, graph: &Graph, folder: Option<&Path>) -> Option<String> {
        let notice = self.poll();
        if !self.open {
            return notice;
        }
        if self.running.is_some() || self.browse.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let shown = theme::Floating::new("export", t!("export.window.title")).show(ctx, |ui| {
            let busy = self.running.is_some();
            ui.add_enabled_ui(!busy, |ui| {
                ui.label(t!("export.window.output"));
                let mut browse = false;
                theme::path_field(ui, &mut self.output, Some(&mut browse));
                if browse {
                    self.browse();
                }
                ui.add_space(theme::SPACE_XS);
                // Every number has the same width: their right edges line up.
                ui.spacing_mut().interact_size.x = theme::FIELD_NUMBER_WIDTH;
                // Every field of the column, numbers included, has this exact size.
                let field = egui::vec2(theme::FIELD_NUMBER_WIDTH, theme::CONTROL_HEIGHT);
                egui::Grid::new("export_settings").num_columns(2).spacing([theme::SPACE_L, theme::SPACE_S]).show(ui, |ui| {
                    ui.label(t!("export.window.duration"));
                    ui.add_sized(field, egui::DragValue::new(&mut self.duration).range(0.1..=36_000.0).speed(0.5));
                    ui.end_row();
                    ui.label(t!("export.window.fps"));
                    ui.add_sized(field, egui::DragValue::new(&mut self.fps).range(1..=240));
                    ui.end_row();
                    ui.label(t!("export.window.size"));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.width).range(2..=8192));
                        ui.label("x");
                        ui.add(egui::DragValue::new(&mut self.height).range(2..=8192));
                        egui::ComboBox::from_id_salt("export_sizes")
                            .width(theme::FIELD_CHOICE_WIDTH)
                            .selected_text(format!("{}x{}", self.width, self.height))
                            .show_ui(ui, |ui| {
                                for (w, h) in SIZES {
                                    if ui.selectable_label((w, h) == (self.width, self.height), format!("{w}x{h}")).clicked() {
                                        (self.width, self.height) = (w, h);
                                    }
                                }
                            });
                    });
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut self.use_position, t!("export.window.use_position"));
                    ui.end_row();
                    if self.use_position {
                        ui.label(t!("export.window.position"));
                        ui.add_sized(field, egui::DragValue::new(&mut self.position).range(0.0..=100_000.0).speed(1.0));
                    } else {
                        ui.label(t!("export.window.start"));
                        ui.add_sized(field, egui::DragValue::new(&mut self.start).range(0.0..=36_000.0).speed(0.1));
                    }
                    ui.end_row();
                    ui.label(t!("export.window.codec"));
                    egui::ComboBox::from_id_salt("export_codec").selected_text(codec_label(self.codec)).show_ui(ui, |ui| {
                        for c in Codec::ALL {
                            ui.selectable_value(&mut self.codec, c, codec_label(c));
                        }
                    });
                    ui.end_row();
                    ui.label(t!("export.window.bitrate"));
                    let auto = t!("export.window.bitrate_auto");
                    ui.add_sized(
                        field,
                        egui::DragValue::new(&mut self.bitrate)
                            .range(0.0..=400.0)
                            .speed(0.5)
                            .custom_formatter(move |v, _| if v == 0.0 { auto.clone() } else { format!("{v:.1}") }),
                    )
                    .on_hover_text(t!("export.window.bitrate_tooltip"));
                    ui.end_row();
                });
                ui.add_space(theme::SPACE_XS);
                theme::window_note(ui, &t!("export.window.unsaved"));
            });
            if let Some(r) = &self.running {
                ui.add_space(theme::SPACE_XS);
                let p = *r.progress.lock().unwrap_or_else(|e| e.into_inner());
                let fraction = if p.total == 0 { 0.0 } else { p.frame as f32 / p.total as f32 };
                ui.add(egui::ProgressBar::new(fraction).text(t!("export.window.progress", frame = p.frame, total = p.total)));
                theme::window_actions(ui, |ui| {
                    if ui.button(t!("export.window.cancel")).clicked() {
                        r.cancel.store(true, Ordering::Relaxed);
                    }
                });
            } else {
                match &self.outcome {
                    Some(Ok(r)) => {
                        ui.add_space(theme::SPACE_XS);
                        ui.add(egui::Label::new(egui::RichText::new(t!("export.window.done", path = r.path.display(), encoder = r.encoder, frames = r.frames)).color(theme::OK)).wrap());
                        for w in &r.warnings {
                            theme::window_note(ui, w);
                        }
                    }
                    Some(Err(e)) => {
                        ui.add_space(theme::SPACE_XS);
                        ui.add(egui::Label::new(egui::RichText::new(t!("export.window.failed", error = e)).color(theme::ERROR_TEXT)).wrap());
                    }
                    None => {}
                }
                let valid = !self.output.trim().is_empty();
                theme::window_actions(ui, |ui| {
                    if theme::button_primary(ui, valid, &t!("export.window.run")).clicked() {
                        self.outcome = None;
                        self.launch(graph, folder);
                    }
                });
            }
        });
        let open = !shown.closed;
        // Closing the window does not stop a running export: it keeps going in the background.
        self.open = open;
        notice
    }
}

fn codec_label(c: Codec) -> String {
    let index = Codec::ALL.iter().position(|x| *x == c).unwrap_or(0);
    projekt_i18n::translate(&format!("node.output.file.param.codec.choice.{index}"), &[])
}

/// True for the `recording` parameter of `output.file`, drawn as a record button.
pub fn has_button(kind: &str, param: &str) -> bool {
    kind == "output.file" && param == "recording"
}

/// Record / stop button of `output.file`. Returns the new value when clicked.
pub fn record_button(ui: &mut egui::Ui, current: &ParamValue, enabled: bool) -> Option<ParamValue> {
    let on = matches!(current, ParamValue::Bool(true));
    let label = if on { t!("export.panel.stop") } else { t!("export.panel.start") };
    let mut b = egui::Button::new(label);
    if on {
        b = b.fill(theme::ERROR);
    }
    ui.add_enabled(enabled, b).clicked().then_some(ParamValue::Bool(!on))
}
