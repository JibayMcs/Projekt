//! egui interface of the Master plugin (about 420 x 300): Projekt state, launch, full screen,
//! automatable parameters (Scene, Noir, Capture) and clip export.

use crate::{MasterHandle, MasterParams};
use nih_plug::prelude::*;
use nih_plug_egui::egui::{self, Color32, RichText};
use nih_plug_egui::widgets::ParamSlider;
use nih_plug_egui::{create_egui_editor, EguiState};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};

pub const WIDTH: u32 = 420;
pub const HEIGHT: u32 = 300;

/// Export formats offered (name, width, height, frames per second). The first is the contract default.
pub const EXPORT_FORMATS: [(&str, i32, i32, i32); 3] =
    [("4K 60", 3840, 2160, 60), ("1440p 60", 2560, 1440, 60), ("1080p 60", 1920, 1080, 60)];

pub fn capture_label(capture: i32) -> String {
    match capture {
        1 => projekt_i18n::t!("plugin.master.capture_armed"),
        2 => projekt_i18n::t!("plugin.master.capture_recording"),
        _ => projekt_i18n::t!("plugin.master.capture_disarmed"),
    }
}

/// State specific to the window (not persisted).
struct UiState {
    format: usize,
    fullscreen: bool,
    /// Last result of a local action (launch, send error).
    local_message: String,
    /// Explorer for the Projekt executable, open in its own thread (the host audio thread is not
    /// blocked): receives the chosen file, `None` if cancelled. In a mutex because the editor
    /// state must be `Sync`; the receiver is only ever used from the interface thread.
    browse: Option<Mutex<Receiver<Option<PathBuf>>>>,
}

pub fn editor(state: Arc<EguiState>, params: Arc<MasterParams>, handle: MasterHandle) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        state,
        UiState { format: 0, fullscreen: false, local_message: String::new(), browse: None },
        |_, _| {},
        move |ctx, setter, ui_state| {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            let api = handle.api();
            let st = api.as_ref().map(|a| a.status()).unwrap_or_default();
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 5.0;

                // En-tete
                ui.horizontal(|ui| {
                    let (color, tip) = if st.connected {
                        (Color32::from_rgb(70, 200, 90), projekt_i18n::t!("plugin.master.connected"))
                    } else {
                        (Color32::from_gray(120), projekt_i18n::t!("plugin.master.disconnected"))
                    };
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 6.0, color);
                    resp.on_hover_text(tip);
                    ui.label(RichText::new(projekt_i18n::t!("plugin.master.title")).strong());
                    ui.separator();
                    let scene = if st.connected && !st.scene.is_empty() { st.scene.clone() } else { projekt_i18n::t!("plugin.master.no_scene") };
                    ui.label(scene);
                });

                // Launch and path
                ui.horizontal(|ui| {
                    // Explorer result, if it was closed since the last frame.
                    if let Some(result) = ui_state.browse.as_mut().map(|rx| rx.get_mut().unwrap_or_else(|e| e.into_inner()).try_recv()) {
                        match result {
                            Err(TryRecvError::Empty) => {}
                            received => {
                                ui_state.browse = None;
                                if let Ok(Some(chosen)) = received {
                                    if let Ok(mut p) = params.projekt_path.write() {
                                        *p = chosen.to_string_lossy().into_owned();
                                    }
                                }
                            }
                        }
                    }
                    let launch = ui.add_enabled(!st.connected && api.is_some(), egui::Button::new(projekt_i18n::t!("plugin.master.launch")));
                    let mut path = params.projekt_path.read().map(|p| p.clone()).unwrap_or_default();
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut path)
                            .hint_text(projekt_i18n::t!("plugin.master.path_hint"))
                            .desired_width(f32::INFINITY),
                    );
                    if ui.add_enabled(ui_state.browse.is_none(), egui::Button::new(projekt_i18n::t!("plugin.master.browse"))).clicked() {
                        ui_state.browse = Some(Mutex::new(open_executable_dialog(&path)));
                    }
                    if edit.changed() {
                        if let Ok(mut p) = params.projekt_path.write() {
                            *p = path.clone();
                        }
                    }
                    if launch.clicked() {
                        if let Some(api) = &api {
                            ui_state.local_message = match api.launch_projekt(&path) {
                                Ok(_) => projekt_i18n::t!("plugin.master.launch_requested"),
                                Err(e) => projekt_i18n::t!("plugin.master.launch_failed", e = e),
                            };
                        }
                    }
                });

                // Full screen (local toggle: Projekt does not send this state back)
                let label = if ui_state.fullscreen { projekt_i18n::t!("plugin.master.fullscreen_exit") } else { projekt_i18n::t!("plugin.master.fullscreen_enter") };
                if ui.add_enabled(api.is_some(), egui::Button::new(label)).clicked() {
                    ui_state.fullscreen = !ui_state.fullscreen;
                    if let Some(api) = &api {
                        if let Err(e) = api.fullscreen(ui_state.fullscreen) {
                            ui_state.local_message = projekt_i18n::t!("plugin.master.send_failed", e = e);
                        }
                    }
                }

                ui.separator();

                // Parametres lies a nih-plug (automatisables, refletent l'automation)
                egui::Grid::new("params").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                    ui.label(projekt_i18n::t!("plugin.master.scene_label"));
                    ui.add(ParamSlider::for_param(&params.scene, setter).with_width(180.0));
                    ui.end_row();
                    ui.label(projekt_i18n::t!("plugin.param.black"));
                    ui.add(ParamSlider::for_param(&params.black, setter).with_width(180.0));
                    ui.end_row();
                    ui.label(projekt_i18n::t!("plugin.param.capture"));
                    ui.horizontal(|ui| {
                        let mut on = params.capture.value();
                        if ui.checkbox(&mut on, "").changed() {
                            setter.begin_set_parameter(&params.capture);
                            setter.set_parameter(&params.capture, on);
                            setter.end_set_parameter(&params.capture);
                        }
                        let color = match st.capture {
                            2 => Color32::from_rgb(230, 70, 70),
                            1 => Color32::from_rgb(230, 170, 50),
                            _ => Color32::GRAY,
                        };
                        ui.colored_label(color, capture_label(st.capture));
                    });
                    ui.end_row();
                });

                ui.separator();

                // Export
                let exporting = st.export_progress >= 0.0;
                ui.horizontal(|ui| {
                    ui.label(projekt_i18n::t!("plugin.master.export_label"));
                    egui::ComboBox::from_id_salt("format")
                        .selected_text(EXPORT_FORMATS[ui_state.format].0)
                        .show_ui(ui, |ui| {
                            for (i, f) in EXPORT_FORMATS.iter().enumerate() {
                                ui.selectable_value(&mut ui_state.format, i, f.0);
                            }
                        });
                    let can = api.is_some() && st.connected && !exporting;
                    if ui.add_enabled(can, egui::Button::new(projekt_i18n::t!("plugin.master.export_clip"))).clicked() {
                        let (_, w, h, f) = EXPORT_FORMATS[ui_state.format];
                        ui_state.local_message.clear();
                        if let Some(Err(e)) = api.as_ref().map(|a| a.export(w, h, f)) {
                            ui_state.local_message = projekt_i18n::t!("plugin.master.send_failed", e = e);
                        }
                    }
                    if ui.add_enabled(exporting, egui::Button::new(projekt_i18n::t!("plugin.master.cancel"))).clicked() {
                        if let Some(Err(e)) = api.as_ref().map(|a| a.export_cancel()) {
                            ui_state.local_message = projekt_i18n::t!("plugin.master.send_failed", e = e);
                        }
                    }
                });
                ui.add(egui::ProgressBar::new(st.export_progress.clamp(0.0, 1.0)).show_percentage());
                let msg = if !ui_state.local_message.is_empty() { &ui_state.local_message } else { &st.message };
                if !msg.is_empty() {
                    ui.add(egui::Label::new(msg.as_str()).wrap());
                }
            });
        },
    )
}

/// Explorer for the Projekt executable, in a thread: the answer comes back on the channel (`None`
/// if the user cancelled). Starts in the folder of `current` if it exists.
fn open_executable_dialog(current: &str) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = mpsc::channel();
    let folder = Path::new(current).parent().filter(|p| p.is_dir()).map(Path::to_path_buf);
    std::thread::spawn(move || {
        let mut dialog = rfd::FileDialog::new().set_title(projekt_i18n::t!("plugin.master.browse_title"));
        if let Some(folder) = folder {
            dialog = dialog.set_directory(folder);
        }
        #[cfg(target_os = "windows")]
        {
            dialog = dialog.add_filter(projekt_i18n::t!("plugin.master.browse_filter"), &["exe"]);
        }
        let _ = tx.send(dialog.pick_file());
    });
    rx
}
