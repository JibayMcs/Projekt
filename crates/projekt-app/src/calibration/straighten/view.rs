//! What the "Straight image" window shows: the photo with the frame, the measurements used, what
//! is right and what is not.

use egui::{Color32, ColorImage, Mesh, Pos2, Rect, RichText, Sense, Shape, Ui, epaint::Vertex, pos2, vec2};
use projekt_graph::camera_warp::{DEFAULT_GAMMA, Frame, Light, MAX_PROJECTORS, Plan};
use projekt_graph::{Graph, NodeId};
use projekt_i18n::t;

use super::super::{Calibration, Source};
use super::{Straighten, problem_text};
use crate::screens::Screen;
use crate::theme;

/// Height of the page, when the screen allows it.
const BODY_HEIGHT: f32 = theme::SPACE_2XL * 21.0;
/// Part of the width the photo takes.
const PHOTO_PART: f32 = 0.6;
/// Smallest side of a frame, over the one of the photo.
const MIN_SIDE: f64 = 0.05;
/// Part of the frame from which a lack is told.
const WORTH_TELLING: f64 = 0.002;

/// What the user asked for.
pub enum Act {
    None,
    /// The choices changed.
    Compute,
    Create,
    /// Several projectors: shows the page to choose them.
    Choose,
    /// Measures these screens.
    Measure(Vec<String>),
}

fn colored(ui: &mut Ui, text: &str, color: Color32) {
    ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
}

fn color_of(light: Light) -> Color32 {
    match light {
        Light::Dark => theme::ERROR.gamma_multiply(0.6),
        Light::Unknown => theme::WARNING.gamma_multiply(0.6),
        Light::One => theme::OK.gamma_multiply(0.12),
        Light::Shared => theme::ACCENT.gamma_multiply(0.4),
    }
}

/// Image of what lights the frame, to lay over it.
pub fn lights(plan: &Plan) -> ColorImage {
    const STEP: usize = 3;
    let size = plan.size.map(|s| s.div_ceil(STEP));
    let pixels = (0..size[0] * size[1]).map(|i| color_of(plan.lights[(i / size[0]) * STEP * plan.size[0] + (i % size[0]) * STEP]));
    ColorImage::new(size, pixels.collect())
}

/// The frame once its corner `n` was dragged to `to`. A frame that is not `free` stays a rectangle
/// of the same proportions, held by the opposite corner.
pub fn drag_corner(frame: &Frame, n: usize, to: [f64; 2], camera: [usize; 2], aspect: f64, free: bool) -> Frame {
    let limit = camera.map(|s| s as f64);
    let to = [0, 1].map(|k| to[k].clamp(0.0, limit[k]));
    if free {
        let mut moved = *frame;
        moved.corners[n] = to;
        return if moved.is_valid() { moved } else { *frame };
    }
    let fixed = frame.corners[(n + 2) % 4];
    // Which way the frame goes from the corner that holds it.
    let way = [if n == 1 || n == 2 { 1.0 } else { -1.0 }, if n >= 2 { 1.0 } else { -1.0 }];
    let room = [0, 1].map(|k| if way[k] > 0.0 { limit[k] - fixed[k] } else { fixed[k] });
    let wanted = [0, 1].map(|k| (to[k] - fixed[k]) * way[k]);
    let width = wanted[0].max(wanted[1] * aspect).min(room[0]).min(room[1] * aspect).max(MIN_SIDE * limit[0]);
    let size = [width, width / aspect];
    Frame::rectangle([0, 1].map(|k| if way[k] > 0.0 { fixed[k] } else { fixed[k] - size[k] }), size)
}

/// The frame moved by `by`, inside the photo.
pub fn drag_all(frame: &Frame, by: [f64; 2], camera: [usize; 2]) -> Frame {
    let by = [0, 1].map(|k| {
        let values = frame.corners.map(|c| c[k]);
        let (low, high) = (values.iter().copied().fold(f64::INFINITY, f64::min), values.iter().copied().fold(f64::NEG_INFINITY, f64::max));
        by[k].clamp(-low, (camera[k] as f64 - high).max(-low))
    });
    Frame { corners: frame.corners.map(|c| [c[0] + by[0], c[1] + by[1]]) }
}

impl Straighten {
    pub fn ui(&mut self, ui: &mut Ui, graph: &Graph, sources: &[NodeId], screens: &[Screen]) -> Act {
        let mut act = Act::None;
        // In place of the instructions: the column on the right may be scrolled away.
        match &self.message {
            Some((good, text)) => colored(ui, text, if *good { theme::OK } else { theme::ERROR_TEXT }),
            None => drop(ui.add(egui::Label::new(t!("calibration_warp.intro")).wrap())),
        }
        ui.add_space(theme::SPACE_M);
        let height = (ui.available_height() - theme::window_actions_height(ui)).min(BODY_HEIGHT);
        let wide = ui.available_width();
        ui.allocate_ui(vec2(wide, height), |ui| {
            ui.set_min_height(height);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(wide * PHOTO_PART, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(wide * PHOTO_PART);
                    self.photo(ui, height, &mut act);
                });
                ui.vertical(|ui| {
                    theme::scroll_list(ui, "calibration-straighten", |ui| {
                        self.choices(ui, graph, sources, &mut act);
                        self.verdict(ui, screens);
                    });
                });
            });
        });
        theme::window_actions(ui, |ui| {
            let ready = matches!(self.plan, Some(Ok(_))) && self.source.is_some() && self.writing.is_none();
            if theme::button_primary(ui, ready, &t!("calibration_warp.create")).clicked() {
                act = Act::Create;
            }
            if ui.add_enabled(self.placed, egui::Button::new(t!("calibration_warp.largest"))).on_hover_text(t!("calibration_warp.largest_tooltip")).clicked() {
                self.placed = false;
                act = Act::Compute;
            }
            if ui.button(t!("calibration_warp.several")).on_hover_text(t!("calibration_warp.several_tooltip")).clicked() {
                act = Act::Choose;
            }
        });
        act
    }

    /// The photo, the frame and its handles.
    fn photo(&mut self, ui: &mut Ui, height: f32, act: &mut Act) {
        let legend = theme::SPACE_2XL * 3.0;
        let area = ui.allocate_exact_size(vec2(ui.available_width(), (height - legend).max(theme::SPACE_2XL * 5.0)), Sense::hover()).0;
        let ratio = self.camera[0].max(1) as f32 / self.camera[1].max(1) as f32;
        let waiting = if self.work.is_some() { t!("calibration_warp.computing") } else { t!("calibration_warp.nothing") };
        let image = theme::paint_image_fit(ui.painter(), area.shrink(theme::HANDLE_RADIUS), 0.0, ratio, self.photo.as_ref().map(|p| p.id()), &waiting);
        if let (Some(frame), Some(_)) = (self.frame, &self.photo) {
            let scale = [image.width() / self.camera[0] as f32, image.height() / self.camera[1] as f32];
            let show = |p: [f64; 2]| pos2(image.left() + p[0] as f32 * scale[0], image.top() + p[1] as f32 * scale[1]);
            let read = |p: Pos2| [f64::from((p.x - image.left()) / scale[0]), f64::from((p.y - image.top()) / scale[1])];
            if let Some(lights) = &self.lights {
                ui.painter().with_clip_rect(area).add(Shape::mesh(over(&frame, lights.id(), show)));
            }
            let corners = frame.corners.map(show);
            for (width, color) in [(theme::STROKE_STRONG + 2.0 * theme::STROKE, Color32::BLACK), (theme::STROKE_STRONG, theme::ACCENT)] {
                ui.painter().add(Shape::closed_line(corners.to_vec(), theme::stroke(width, color)));
            }
            let mut moved = None;
            let mut done = false;
            let body = ui.interact(Rect::from_points(&corners).intersect(image), ui.scope_id().with("frame"), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
            if body.dragged() {
                let by = body.drag_delta();
                moved = Some(drag_all(&frame, [f64::from(by.x / scale[0]), f64::from(by.y / scale[1])], self.camera));
            }
            done |= body.drag_stopped();
            for (n, at) in corners.into_iter().enumerate() {
                let reach = Rect::from_center_size(at, egui::Vec2::splat(theme::CONTROL_HEIGHT));
                let handle = ui.interact(reach, ui.scope_id().with(("corner", n)), Sense::drag()).on_hover_cursor(egui::CursorIcon::Crosshair);
                if let Some(to) = handle.interact_pointer_pos().filter(|_| handle.dragged()) {
                    moved = Some(drag_corner(&frame, n, read(to), self.camera, self.aspect, self.free));
                }
                done |= handle.drag_stopped();
                let color = if handle.hovered() || handle.dragged() { theme::TEXT_HEADER } else { theme::ACCENT };
                ui.painter().circle_filled(at, theme::HANDLE_RADIUS + theme::HANDLE_HALO, Color32::BLACK);
                ui.painter().circle_filled(at, theme::HANDLE_RADIUS, color);
            }
            if let Some(moved) = moved {
                (self.frame, self.placed) = (Some(moved), true);
                // What lights the old place says nothing of the new one.
                (self.work, self.plan, self.lights) = (None, None, None);
            }
            if done && self.placed && self.plan.is_none() {
                *act = Act::Compute;
            }
        }
        ui.horizontal_wrapped(|ui| {
            for (light, text) in [
                (Light::Shared, t!("calibration_warp.legend.shared")),
                (Light::Unknown, t!("calibration_warp.legend.unknown")),
                (Light::Dark, t!("calibration_warp.legend.dark")),
            ] {
                let side = theme::STATUS_DOT * 1.5;
                let square = ui.allocate_exact_size(vec2(side, theme::TEXT_BODY), Sense::hover()).0;
                let color = color_of(light).to_opaque();
                ui.painter().rect_filled(Rect::from_center_size(square.center(), vec2(side, side)), 1.0, color);
                ui.label(RichText::new(text).size(theme::TEXT_SMALL).color(theme::TEXT_SOFT));
            }
        });
        theme::window_note(ui, &t!("calibration_warp.point_of_view"));
    }

    fn choices(&mut self, ui: &mut Ui, graph: &Graph, sources: &[NodeId], act: &mut Act) {
        theme::window_section(ui, &t!("calibration_warp.measurements"), true);
        let count = self.entries.iter().filter(|(_, chosen)| *chosen).count();
        for (entry, chosen) in &mut self.entries {
            if entry.damaged.is_some() {
                continue;
            }
            let enabled = *chosen || count < MAX_PROJECTORS;
            let text = t!("calibration_warp.measurement", name = entry.name, output = entry.output);
            if ui.add_enabled(enabled, egui::Checkbox::new(chosen, text)).changed() {
                *act = Act::Compute;
            }
        }
        if matches!(act, Act::Compute) {
            self.photo = None;
        }

        theme::window_section(ui, &t!("calibration_warp.image"), false);
        let name = |id: NodeId| graph.path(id).unwrap_or_default();
        if sources.is_empty() {
            colored(ui, &t!("calibration_warp.no_source"), theme::WARNING);
        } else {
            let selected = self.source.map(name).unwrap_or_default();
            egui::ComboBox::from_id_salt("calibration-straighten-source").width(ui.available_width() - theme::SPACE_L).truncate().selected_text(selected).show_ui(ui, |ui| {
                for id in sources {
                    ui.selectable_value(&mut self.source, Some(*id), name(*id));
                }
            });
        }
        if ui.checkbox(&mut self.free, t!("calibration_warp.free")).on_hover_text(t!("calibration_warp.free_tooltip")).changed() && !self.free {
            self.placed = false;
            *act = Act::Compute;
        }
        if count > 1 {
            ui.horizontal(|ui| {
                ui.label(t!("calibration_warp.gamma")).on_hover_text(t!("calibration_warp.gamma_tooltip"));
                let mut gamma = self.gamma.unwrap_or(DEFAULT_GAMMA);
                let field = ui.add(egui::DragValue::new(&mut gamma).range(1.0..=3.0).speed(0.01).fixed_decimals(2)).on_hover_text(t!("calibration_warp.gamma_tooltip"));
                if field.changed() {
                    self.gamma = Some(gamma);
                }
                // Not at each step of the gesture.
                if field.drag_stopped() || (field.changed() && !field.dragged()) {
                    *act = Act::Compute;
                }
            });
        }
    }

    /// What was found: errors, doubts, then what is right.
    fn verdict(&self, ui: &mut Ui, screens: &[Screen]) {
        ui.add_space(theme::SPACE_M);
        if self.work.is_some() || self.writing.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(if self.writing.is_some() { t!("calibration_warp.writing") } else { t!("calibration_warp.computing") });
            });
        }
        match &self.plan {
            Some(Err(problem)) => colored(ui, &problem_text(*problem, &self.loaded), theme::ERROR_TEXT),
            Some(Ok(plan)) => self.quality(ui, plan, screens),
            None if self.work.is_none() && self.frame.is_none() && !self.loaded.is_empty() => {
                colored(ui, &t!("calibration_warp.problem.no_frame"), theme::ERROR_TEXT);
            }
            None => {}
        }
    }

    fn quality(&self, ui: &mut Ui, plan: &Plan, screens: &[Screen]) {
        let percent = |part: f64| format!("{:.1}", part * 100.0);
        let several = plan.parts.len() > 1;
        let (dark, unknown, shared) = (plan.part(Light::Dark), plan.part(Light::Unknown), plan.part(Light::Shared));
        if dark > WORTH_TELLING {
            colored(ui, &t!("calibration_warp.dark", percent = percent(dark)), theme::ERROR_TEXT);
        }
        if unknown > WORTH_TELLING {
            colored(ui, &t!("calibration_warp.unknown", percent = percent(unknown)), theme::WARNING);
        }
        if dark <= WORTH_TELLING && unknown <= WORTH_TELLING {
            colored(ui, &t!("calibration_warp.covered"), theme::OK);
        }
        for (part, (_, measurement)) in plan.parts.iter().zip(&self.loaded) {
            // "Under" this value: rounded up.
            let pixels = format!("{:.1}", ((part.error.most * 10.0).ceil() / 10.0).max(0.1));
            ui.add(egui::Label::new(t!("calibration_warp.error_of", name = measurement.name, pixels = pixels)).wrap());
        }
        if several {
            if shared > WORTH_TELLING {
                ui.add(egui::Label::new(t!("calibration_warp.shared", percent = percent(shared))).wrap());
            } else {
                colored(ui, &t!("calibration_warp.not_shared"), theme::WARNING);
            }
            let together = self.control.as_ref().filter(|(paths, _)| self.loaded.iter().all(|(p, _)| paths.contains(p)));
            match together {
                Some((_, motion)) => colored(ui, &t!("calibration_warp.camera_still", pixels = format!("{motion:.2}")), theme::OK),
                None => colored(ui, &t!("calibration_warp.camera_unknown"), theme::WARNING),
            }
            theme::window_note(ui, &t!("calibration_warp.files"));
        }
        for (_, measurement) in &self.loaded {
            if !screens.iter().any(|s| s.name == measurement.output) {
                theme::window_note(ui, &t!("calibration_warp.screen_missing", name = measurement.output));
            }
        }
    }
}

/// The image `texture` stretched over the frame, in perspective.
fn over(frame: &Frame, texture: egui::TextureId, show: impl Fn([f64; 2]) -> Pos2) -> Mesh {
    const N: u32 = 12;
    let mut mesh = Mesh::with_texture(texture);
    for i in 0..(N + 1) * (N + 1) {
        let uv = [i % (N + 1), i / (N + 1)].map(|c| f64::from(c) / f64::from(N));
        mesh.vertices.push(Vertex { pos: show(frame.place(uv)), uv: pos2(uv[0] as f32, uv[1] as f32), color: Color32::WHITE });
    }
    for j in 0..N {
        for i in 0..N {
            let at = j * (N + 1) + i;
            mesh.add_triangle(at, at + 1, at + N + 1);
            mesh.add_triangle(at + 1, at + N + 2, at + N + 1);
        }
    }
    mesh
}

impl Calibration {
    /// Page to choose the projectors to measure one after the other.
    pub(super) fn choose_projectors(&mut self, ui: &mut Ui, screens: &[Screen]) -> Act {
        let Some(chosen) = &mut self.straighten.choosing else { return Act::None };
        chosen.resize(screens.len(), false);
        let mut act = Act::None;
        ui.add(egui::Label::new(t!("calibration_warp.series.intro")).wrap());
        theme::window_section(ui, &t!("calibration_warp.series.projectors"), false);
        for (screen, chosen) in screens.iter().zip(chosen.iter_mut()) {
            ui.checkbox(chosen, screen.label());
        }
        let targets: Vec<String> = screens.iter().zip(chosen.iter()).filter(|(_, c)| **c).map(|(s, _)| s.name.clone()).collect();
        if screens.len() < 2 {
            colored(ui, &t!("calibration_warp.series.one_screen"), theme::WARNING);
        } else if screens.iter().zip(chosen.iter()).any(|(s, c)| s.main && *c) {
            colored(ui, &t!("calibration.choose.same_screen"), theme::WARNING);
        }
        theme::window_section(ui, &t!("calibration.choose.source"), false);
        for (source, name) in
            [(Source::Camera, t!("calibration.source.camera")), (Source::Phone, t!("calibration.source.phone")), (Source::File, t!("calibration.source.file"))]
        {
            ui.radio_value(&mut self.source, source, name);
        }
        theme::window_note(ui, &if self.source == Source::Camera { t!("calibration_warp.series.camera_note") } else { t!("calibration_warp.series.film_note") });
        let ready = (2..=MAX_PROJECTORS).contains(&targets.len());
        theme::window_actions(ui, |ui| {
            if theme::button_primary(ui, ready, &t!("calibration_warp.series.start")).clicked() {
                act = Act::Measure(targets);
            }
            if ui.button(t!("calibration.back")).clicked() {
                self.straighten.choosing = None;
            }
        });
        act
    }
}
