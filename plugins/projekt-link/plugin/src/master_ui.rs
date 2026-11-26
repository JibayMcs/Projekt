//! Interface egui du plugin Master (environ 420 x 300) : etat de Projekt, lancement, plein ecran,
//! parametres automatisables (Scene, Noir, Capture) et export du clip.

use crate::{MasterHandle, MasterParams};
use nih_plug::prelude::*;
use nih_plug_egui::egui::{self, Color32, RichText};
use nih_plug_egui::widgets::ParamSlider;
use nih_plug_egui::{create_egui_editor, EguiState};
use std::sync::Arc;

pub const WIDTH: u32 = 420;
pub const HEIGHT: u32 = 300;

/// Formats d'export proposes (nom, largeur, hauteur, images par seconde). Le premier est le defaut du contrat.
pub const EXPORT_FORMATS: [(&str, i32, i32, i32); 3] =
    [("4K 60", 3840, 2160, 60), ("1440p 60", 2560, 1440, 60), ("1080p 60", 1920, 1080, 60)];

pub fn capture_label(capture: i32) -> &'static str {
    match capture {
        1 => "Armée",
        2 => "Enregistre",
        _ => "Désarmée",
    }
}

/// Etat propre a la fenetre (non persiste).
struct UiState {
    format: usize,
    fullscreen: bool,
    /// Dernier retour d'une action locale (lancement, erreur d'envoi).
    local_message: String,
}

pub fn editor(state: Arc<EguiState>, params: Arc<MasterParams>, handle: MasterHandle) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        state,
        UiState { format: 0, fullscreen: false, local_message: String::new() },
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
                        (Color32::from_rgb(70, 200, 90), "Projekt connecté")
                    } else {
                        (Color32::from_gray(120), "Projekt déconnecté")
                    };
                    let (rect, resp) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                    ui.painter().circle_filled(rect.center(), 6.0, color);
                    resp.on_hover_text(tip);
                    ui.label(RichText::new("Projekt Link").strong());
                    ui.separator();
                    let scene = if st.connected && !st.scene.is_empty() { st.scene.as_str() } else { "Aucune scène" };
                    ui.label(scene);
                });

                // Lancement et chemin
                ui.horizontal(|ui| {
                    let launch = ui.add_enabled(!st.connected && api.is_some(), egui::Button::new("Lancer Projekt"));
                    let mut path = params.projekt_path.read().map(|p| p.clone()).unwrap_or_default();
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut path)
                            .hint_text("Chemin de Projekt (vide : par défaut)")
                            .desired_width(f32::INFINITY),
                    );
                    if edit.changed() {
                        if let Ok(mut p) = params.projekt_path.write() {
                            *p = path.clone();
                        }
                    }
                    if launch.clicked() {
                        if let Some(api) = &api {
                            ui_state.local_message = match api.launch_projekt(&path) {
                                Ok(_) => "Lancement de Projekt demandé.".to_string(),
                                Err(e) => format!("Lancement impossible : {e}"),
                            };
                        }
                    }
                });

                // Plein ecran (bascule locale : Projekt ne renvoie pas cet etat)
                let label = if ui_state.fullscreen { "Quitter le plein écran" } else { "Projecteur plein écran" };
                if ui.add_enabled(api.is_some(), egui::Button::new(label)).clicked() {
                    ui_state.fullscreen = !ui_state.fullscreen;
                    if let Some(api) = &api {
                        if let Err(e) = api.fullscreen(ui_state.fullscreen) {
                            ui_state.local_message = format!("Envoi impossible : {e}");
                        }
                    }
                }

                ui.separator();

                // Parametres lies a nih-plug (automatisables, refletent l'automation)
                egui::Grid::new("params").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                    ui.label("Scène (0 = inchangée)");
                    ui.add(ParamSlider::for_param(&params.scene, setter).with_width(180.0));
                    ui.end_row();
                    ui.label("Noir");
                    ui.add(ParamSlider::for_param(&params.black, setter).with_width(180.0));
                    ui.end_row();
                    ui.label("Capture");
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
                    ui.label("Export");
                    egui::ComboBox::from_id_salt("format")
                        .selected_text(EXPORT_FORMATS[ui_state.format].0)
                        .show_ui(ui, |ui| {
                            for (i, f) in EXPORT_FORMATS.iter().enumerate() {
                                ui.selectable_value(&mut ui_state.format, i, f.0);
                            }
                        });
                    let can = api.is_some() && st.connected && !exporting;
                    if ui.add_enabled(can, egui::Button::new("Exporter le clip")).clicked() {
                        let (_, w, h, f) = EXPORT_FORMATS[ui_state.format];
                        ui_state.local_message.clear();
                        if let Some(Err(e)) = api.as_ref().map(|a| a.export(w, h, f)) {
                            ui_state.local_message = format!("Envoi impossible : {e}");
                        }
                    }
                    if ui.add_enabled(exporting, egui::Button::new("Annuler")).clicked() {
                        if let Some(Err(e)) = api.as_ref().map(|a| a.export_cancel()) {
                            ui_state.local_message = format!("Envoi impossible : {e}");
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
