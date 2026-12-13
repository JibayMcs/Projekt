//! The performance view: plays a set without showing the graph.
//!
//! It replaces the graph editor in the main window (the output windows keep running) and gathers
//! what a live show needs on one screen: a large preview of the chosen output, a grid of preset
//! pads, the cue column (current, next, fade progress, GO and Back), the Master black and the
//! control panels in play mode. It reuses the existing bricks: the cue player and the presets of
//! `cues_panel`, the panels of `panels`, the black of `master::Remote`. Nothing here edits the
//! structure of the graph; the application also refuses the structural actions while the view is
//! shown (see `App::run`), and the panels never leave play mode here (the padlock in the header).
//!
//! - [`keys`]: keyboard routing, key to [`keys::Action`] (pure, tested);
//! - [`layout`]: the blocks and the size of the pad grid (pure, tested);
//! - [`store`]: what is remembered between launches (the preferences, see its documentation).

pub mod keys;
pub mod layout;
pub mod store;

use std::time::{Duration, Instant};

use egui::{Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, ViewportCommand, pos2, vec2};
use projekt_engine::Engine;
use projekt_engine::cues::CueAction;
use projekt_graph::{Graph, History, NodeId, PresetId};
use projekt_i18n::t;

use crate::cues_panel::CuePanel;
use crate::midi_learn::MidiLearn;
use crate::panels::{PanelsWindow, values};
use crate::theme;
use keys::Action;
use store::Stored;

/// Gap between the blocks (points).
const GAP: f32 = 8.0;
/// A MIDI message lights the indicator for this long.
const MIDI_LIGHT: Duration = Duration::from_millis(250);
/// Default and limits of the fade to black (seconds).
pub const FADE_DEFAULT: f32 = 2.0;
const FADE_MAX: f32 = 20.0;

/// Index of the cue GO plays: the first one before any GO, then the next; `None` at the end.
pub fn next_cue_index(current: Option<usize>, count: usize) -> Option<usize> {
    let next = current.map_or(0, |c| c + 1);
    (next < count).then_some(next)
}

/// Index of the cue Back plays; `None` before the first GO or on the first cue.
pub fn previous_cue_index(current: Option<usize>) -> Option<usize> {
    current.and_then(|c| c.checked_sub(1))
}

/// Name of the cue at `index`: its label, else the name of its preset.
pub fn cue_title(g: &Graph, index: usize) -> Option<String> {
    let cue = g.show().cues().get(index)?;
    if !cue.label.trim().is_empty() {
        return Some(cue.label.clone());
    }
    Some(g.show().preset(cue.preset).map_or_else(|| "?".to_string(), |p| p.name.clone()))
}

/// Black after `dt` seconds of a fade of `seconds` toward `goal` (0 normal, 1 black): a constant
/// speed, the whole fade lasting `seconds`; no duration: at once.
pub fn step_black(current: f32, goal: f32, dt: f32, seconds: f32) -> f32 {
    if seconds <= 0.0 || !dt.is_finite() {
        return goal;
    }
    let step = dt.max(0.0) / seconds;
    if goal > current { (current + step).min(goal) } else { (current - step).max(goal) }
}

/// Goal of the next press of the black key: back to the image when it is (or is going) black,
/// black otherwise. `fading_to`: the goal of the fade in progress.
pub fn next_black_goal(current: f32, fading_to: Option<f32>) -> f32 {
    if fading_to.unwrap_or(current) >= 0.5 { 0.0 } else { 1.0 }
}

/// Colour of the pad of a preset: a hue derived from its id (golden ratio steps, so neighbours
/// differ), dark enough to keep the white label readable.
pub fn pad_color(id: PresetId) -> Color32 {
    let hue = (id.0 as f32 * 0.381_966).fract();
    egui::ecolor::Hsva::new(hue, 0.55, 0.5, 1.0).into()
}

/// Facts shown by the indicators of the header.
pub struct Indicators {
    pub fps: f32,
    /// GPU time of a frame (milliseconds), `None` when it is not measured.
    pub gpu_ms: Option<f32>,
    /// State of Projekt Link (Ableton): text and colour.
    pub ableton: (String, Color32),
}

/// What the view needs from the application for a frame.
pub struct Env<'a> {
    pub history: &'a mut History,
    pub engine: &'a Engine,
    pub cues: &'a mut CuePanel,
    pub panels: &'a mut PanelsWindow,
    pub learn: &'a mut MidiLearn,
    pub gesture: u64,
    /// Master fade to black (0 normal, 1 black).
    pub black: &'a mut f32,
    /// The output nodes with their path, for the list.
    pub outputs: &'a [(NodeId, String)],
    pub texture: &'a dyn Fn(NodeId) -> Option<egui::TextureId>,
    pub info: &'a Indicators,
}

/// What a frame of the view asks of the application.
#[derive(Default)]
pub struct Outcome {
    pub errors: Vec<String>,
    /// Leave the view (the exit button).
    pub leave: bool,
}

/// State of the performance view.
pub struct PerformanceView {
    /// The view replaces the editor.
    pub active: bool,
    /// Output shown in the preview (the first one when it is gone or unset).
    pub output: Option<NodeId>,
    /// Preset of the pad pressed last: it is the one fading in (a GO clears it).
    recalled: Option<PresetId>,
    /// Seconds of the fade to black.
    pub fade: f32,
    /// Goal of the fade to black in progress.
    goal: Option<f32>,
    last_tick: Option<Instant>,
    /// What was last written to the preferences.
    saved: Stored,
}

impl Default for PerformanceView {
    fn default() -> Self {
        Self { active: false, output: None, recalled: None, fade: FADE_DEFAULT, goal: None, last_tick: None, saved: Stored::default() }
    }
}

impl PerformanceView {
    /// The view restored from the preferences; the panel is given to the panels window.
    pub fn restore(stored: Stored, panels: &mut PanelsWindow) -> Self {
        if let Some(p) = stored.panel {
            panels.select_panel(projekt_graph::PanelId(p));
        }
        Self {
            active: stored.active,
            output: stored.output.map(NodeId),
            fade: stored.fade.map_or(FADE_DEFAULT, |f| f.clamp(0.0, FADE_MAX)),
            saved: stored,
            ..Self::default()
        }
    }

    /// The state to remember now.
    pub fn stored(&self, panels: &PanelsWindow) -> Stored {
        Stored { active: self.active, output: self.output.map(|n| n.0), panel: panels.selected_panel().map(|p| p.0), fade: Some(self.fade) }
    }

    /// Returns the state to write when it changed since the last call.
    pub fn changed(&mut self, panels: &PanelsWindow) -> Option<Stored> {
        let now = self.stored(panels);
        (now != self.saved).then(|| {
            self.saved = now;
            now
        })
    }

    /// Forgets what belongs to the open project (another one is loaded).
    pub fn reset(&mut self) {
        self.recalled = None;
        self.goal = None;
        self.last_tick = None;
    }

    /// Enters or leaves the view.
    /// False while the view is shown: the MIDI learn (menus and waiting) is locked, see `App::ui`.
    pub fn learning_allowed(&self) -> bool {
        !self.active
    }

    pub fn toggle(&mut self, panels: &mut PanelsWindow) {
        self.active = !self.active;
        if self.active {
            panels.stop_editing();
        }
    }

    /// True while a fade to black runs: keep drawing frames.
    pub fn animating(&self) -> bool {
        self.goal.is_some()
    }

    /// Advances the fade to black (every frame, shown or not).
    pub fn tick(&mut self, now: Instant, black: &mut f32) {
        let Some(goal) = self.goal else { return };
        let dt = self.last_tick.map_or(0.0, |t| now.duration_since(t).as_secs_f32());
        self.last_tick = Some(now);
        *black = step_black(*black, goal, dt, self.fade);
        if (*black - goal).abs() < 1e-4 {
            *black = goal;
            self.goal = None;
            self.last_tick = None;
        }
    }

    /// Plays an action of the view (keyboard or buttons); the view toggle is the application's.
    pub fn run(&mut self, action: Action, history: &mut History, cues: &mut CuePanel, black: f32) -> Result<(), String> {
        match action {
            Action::Toggle => Ok(()),
            Action::Go => {
                self.recalled = None;
                cues.trigger(history, CueAction::Next).map(|_| ())
            }
            Action::Back => {
                self.recalled = None;
                cues.trigger(history, CueAction::Previous).map(|_| ())
            }
            Action::Pad(i) => {
                let Some(id) = history.graph().show().presets().get(i).map(|p| p.id) else { return Ok(()) };
                let (fade, curve) = values::pad_fade(history.graph().show().cues(), id);
                cues.trigger(history, CueAction::Recall { preset: id, fade, curve })?;
                self.recalled = Some(id);
                Ok(())
            }
            Action::Black => {
                self.goal = Some(next_black_goal(black, self.goal));
                self.last_tick = None;
                Ok(())
            }
        }
    }

    /// Immediate cut to black, or back to the image.
    fn cut(&mut self, black: &mut f32) {
        self.goal = None;
        self.last_tick = None;
        *black = if *black >= 0.5 { 0.0 } else { 1.0 };
    }

    /// The preset whose pad is lit: the one fading in.
    fn lit(&self, g: &Graph, cues: &CuePanel) -> Option<PresetId> {
        if !cues.player.fading() {
            return None;
        }
        self.recalled.or_else(|| cues.player.current().and_then(|i| g.show().cues().get(i)).map(|c| c.preset))
    }

    /// Draws the view in `ui` (the whole central area) and plays what is asked.
    pub fn show(&mut self, ui: &mut Ui, env: &mut Env) -> Outcome {
        let mut out = Outcome::default();
        let mut asked: Vec<Action> = Vec::new();
        self.header(ui, env, &mut out);
        ui.add_space(GAP * 0.5);
        let regions = layout::regions(ui.available_rect_before_wrap(), GAP);
        ui.scope_builder(UiBuilder::new().max_rect(regions.preview), |ui| self.preview(ui, env));
        ui.scope_builder(UiBuilder::new().max_rect(regions.pads), |ui| self.pads(ui, env, &mut asked));
        ui.scope_builder(UiBuilder::new().max_rect(regions.side), |ui| {
            self.cues_block(ui, env, &mut asked);
            ui.add_space(GAP);
            self.master_block(ui, env, &mut asked);
            ui.add_space(GAP);
            self.panels_block(ui, env, &mut out);
        });
        for a in asked {
            if let Err(e) = self.run(a, env.history, env.cues, *env.black) {
                out.errors.push(e);
            }
        }
        if self.goal.is_some() || env.cues.fading() {
            ui.ctx().request_repaint();
        }
        out
    }

    fn header(&mut self, ui: &mut Ui, env: &mut Env, out: &mut Outcome) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("perfview.title")).strong().color(theme::TEXT_HEADER));
            ui.label(RichText::new(egui_phosphor::regular::LOCK).color(theme::OK).size(16.0)).on_hover_text(t!("perfview.lock.tooltip"));
            ui.separator();
            ui.label(RichText::new(t!("perfview.output.label")).color(theme::TEXT_SOFT));
            let shown = self.shown_output(env.outputs);
            let text = env.outputs.iter().find(|(n, _)| Some(*n) == shown).map_or_else(|| t!("perfview.output.none"), |(_, p)| p.clone());
            egui::ComboBox::from_id_salt("perfview-output").selected_text(text).width(180.0).show_ui(ui, |ui| {
                for (n, path) in env.outputs {
                    if ui.selectable_label(Some(*n) == shown, path).clicked() {
                        self.output = Some(*n);
                    }
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::icon_button(ui, egui_phosphor::regular::X, &t!("perfview.exit.tooltip")).clicked() {
                    out.leave = true;
                }
                let fullscreen = ui.ctx().input(|i| i.viewport().fullscreen.unwrap_or(false));
                let (icon, tip) = if fullscreen {
                    (egui_phosphor::regular::ARROWS_IN, t!("perfview.fullscreen.leave"))
                } else {
                    (egui_phosphor::regular::ARROWS_OUT, t!("perfview.fullscreen.enter"))
                };
                if theme::icon_button(ui, icon, &tip).clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
                }
                ui.separator();
                self.indicators(ui, env);
            });
        });
    }

    /// Output shown: the chosen one if it still exists, else the first.
    fn shown_output(&self, outputs: &[(NodeId, String)]) -> Option<NodeId> {
        self.output.filter(|n| outputs.iter().any(|(o, _)| o == n)).or_else(|| outputs.first().map(|(n, _)| *n))
    }

    /// Frame rate, GPU cost, Ableton and MIDI (right to left).
    fn indicators(&self, ui: &mut Ui, env: &Env) {
        let heard = env.panels.midi_heard_at().filter(|t| t.elapsed() < MIDI_LIGHT);
        let (rect, resp) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
        let color = if heard.is_some() { theme::OK } else { theme::BORDER_NODE };
        ui.painter().circle_filled(rect.center(), 5.0, color);
        resp.on_hover_text(t!("perfview.midi.tooltip"));
        ui.label(RichText::new(t!("perfview.midi.label")).color(theme::TEXT_SOFT));
        if let Some(t) = heard {
            ui.ctx().request_repaint_after(MIDI_LIGHT.saturating_sub(t.elapsed()));
        }
        ui.separator();
        let (text, color) = &env.info.ableton;
        ui.label(RichText::new(text).color(*color)).on_hover_text(t!("perfview.ableton.tooltip"));
        ui.separator();
        let gpu = match env.info.gpu_ms {
            Some(ms) => RichText::new(t!("perfview.gpu.value", ms = format!("{ms:.1}"))).color(crate::performance::color_part(crate::performance::part_budget(ms))),
            None => RichText::new(t!("perfview.gpu.none")).color(theme::TEXT_SOFT),
        };
        ui.label(gpu.monospace()).on_hover_text(t!("perfview.gpu.tooltip"));
        ui.separator();
        ui.label(RichText::new(t!("perfview.fps.value", fps = format!("{:.0}", env.engine.output_frame_rate()))).monospace()).on_hover_text(t!("perfview.fps.tooltip", ui = format!("{:.0}", env.info.fps)));
    }

    fn preview(&self, ui: &mut Ui, env: &Env) {
        let area = ui.max_rect();
        let p = ui.painter_at(area);
        p.rect_filled(area, CornerRadius::same(8), Color32::BLACK);
        let shown = self.shown_output(env.outputs);
        match shown.and_then(|n| (env.texture)(n).map(|t| (n, t))) {
            Some((n, texture)) => {
                let (w, h) = env.engine.size(n).unwrap_or(env.engine.resolution());
                let rect = layout::fit_rect(area.shrink(2.0), w as f32 / h.max(1) as f32);
                p.image(texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                // The Master black veils the preview as it veils the output windows.
                if *env.black > 0.0 {
                    p.rect_filled(rect, 0.0, Color32::from_black_alpha((*env.black * 255.0).round() as u8));
                }
            }
            None => {
                p.text(area.center(), Align2::CENTER_CENTER, t!("perfview.preview.empty"), FontId::proportional(15.0), theme::TEXT_SOFT);
            }
        }
        p.rect_stroke(area, CornerRadius::same(8), Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
    }

    fn pads(&self, ui: &mut Ui, env: &Env, asked: &mut Vec<Action>) {
        let area = ui.max_rect();
        let g = env.history.graph();
        let presets: Vec<(PresetId, String)> = g.show().presets().iter().map(|p| (p.id, p.name.clone())).collect();
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("perfview.pads.title")).strong());
            ui.weak(t!("perfview.keys_hint"));
        });
        if presets.is_empty() {
            ui.add_space(8.0);
            ui.weak(t!("perfview.pads.empty"));
            return;
        }
        let lit = self.lit(g, env.cues);
        let status = env.cues.player.status(g);
        let room = ui.available_size();
        let grid = layout::pad_grid(presets.len(), room.x, room.y, GAP * 0.75);
        let gap = GAP * 0.75;
        egui::ScrollArea::vertical().id_salt("perfview-pads").max_height(room.y).auto_shrink([false, false]).show(ui, |ui| {
            let total = vec2(
                grid.columns as f32 * (grid.cell + gap) - gap,
                grid.rows as f32 * (grid.cell + gap) - gap,
            );
            let (origin, _) = ui.allocate_exact_size(total.min(vec2(area.width(), f32::MAX)), Sense::hover());
            for (i, (id, name)) in presets.iter().enumerate() {
                let (col, row) = (i % grid.columns, i / grid.columns);
                let rect = Rect::from_min_size(origin.min + vec2(col as f32 * (grid.cell + gap), row as f32 * (grid.cell + gap)), vec2(grid.cell, grid.cell));
                let resp = ui.interact(rect, ui.scope_id().with(("pad", id.0)), Sense::click());
                let is_lit = lit == Some(*id);
                draw_pad(ui, rect, i, name, pad_color(*id), is_lit, resp.hovered(), status.progress);
                if resp.clicked() {
                    asked.push(Action::Pad(i));
                }
            }
        });
    }

    fn cues_block(&self, ui: &mut Ui, env: &Env, asked: &mut Vec<Action>) {
        let g = env.history.graph();
        let status = env.cues.player.status(g);
        block(ui, |ui| {
            ui.label(RichText::new(t!("perfview.cues.title")).strong());
            let line = |ui: &mut Ui, label: String, value: Option<String>, big: bool| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(label).color(theme::TEXT_SOFT));
                    let text = value.unwrap_or_else(|| t!("perfview.cues.none"));
                    ui.label(if big { RichText::new(text).size(20.0).strong().color(theme::TEXT_HEADER) } else { RichText::new(text) });
                });
            };
            line(ui, t!("perfview.cues.current"), status.current.and_then(|i| cue_title(g, i)), true);
            let next = next_cue_index(status.current, status.count);
            line(ui, t!("perfview.cues.next"), next.and_then(|i| cue_title(g, i)), false);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(5), theme::BACKGROUND_HOLLOW);
            let filled = Rect::from_min_size(rect.min, vec2(rect.width() * status.progress.clamp(0.0, 1.0), rect.height()));
            ui.painter().rect_filled(filled, CornerRadius::same(5), if status.fading { theme::ACCENT } else { theme::OK });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
                let back = ui.add_enabled(previous_cue_index(status.current).is_some(), egui::Button::new(RichText::new(format!("{} {}", egui_phosphor::regular::SKIP_BACK, t!("perfview.cues.back"))).size(16.0)).min_size(vec2(width, 40.0)));
                if back.clicked() {
                    asked.push(Action::Back);
                }
                let go = ui.add_enabled(next.is_some(), egui::Button::new(RichText::new(format!("{} {}", egui_phosphor::regular::PLAY, t!("perfview.cues.go"))).size(18.0).strong()).fill(theme::ACCENT.gamma_multiply(0.45)).min_size(vec2(width, 40.0)));
                if go.clicked() {
                    asked.push(Action::Go);
                }
            });
        });
    }

    fn master_block(&mut self, ui: &mut Ui, env: &mut Env, asked: &mut Vec<Action>) {
        block(ui, |ui| {
            ui.label(RichText::new(t!("perfview.master.title")).strong());
            ui.horizontal(|ui| {
                let black = *env.black >= 0.5;
                let width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
                let fade = egui::Button::new(RichText::new(t!("perfview.master.fade.label")).size(15.0)).selected(black).min_size(vec2(width, 34.0));
                if ui.add(fade).on_hover_text(t!("perfview.master.fade.tooltip")).clicked() {
                    asked.push(Action::Black);
                }
                let cut = egui::Button::new(RichText::new(t!("perfview.master.cut.label")).size(15.0)).selected(black && self.goal.is_none()).min_size(vec2(width, 34.0));
                if ui.add(cut).on_hover_text(t!("perfview.master.cut.tooltip")).clicked() {
                    self.cut(env.black);
                }
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("perfview.master.time")).color(theme::TEXT_SOFT));
                ui.add(egui::Slider::new(&mut self.fade, 0.0..=FADE_MAX).suffix(" s").step_by(0.1));
            });
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(3), theme::BACKGROUND_HOLLOW);
            ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(rect.width() * env.black.clamp(0.0, 1.0), rect.height())), CornerRadius::same(3), theme::WARNING);
        });
    }

    fn panels_block(&mut self, ui: &mut Ui, env: &mut Env, out: &mut Outcome) {
        block(ui, |ui| {
            ui.label(RichText::new(t!("perfview.panels.title")).strong());
            // Play mode only: the panels never learn a control here (see `PanelsWindow::embedded`).
            let mut panel_env = crate::panels::Env { history: &mut *env.history, engine: env.engine, cues: &mut *env.cues, learn: &mut *env.learn, gesture: env.gesture, learn_allowed: false };
            out.errors.extend(env.panels.embedded(ui, &mut panel_env));
        });
    }
}

/// A rounded block of the side column.
fn block(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    egui::Frame::new().fill(theme::BACKGROUND_PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(CornerRadius::same(8)).inner_margin(8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui);
    });
}

/// Paints a pad: colour, number (keys 1 to 9), name, and while its preset fades in a lit border and
/// the progress of the fade along the bottom.
#[allow(clippy::too_many_arguments)]
fn draw_pad(ui: &Ui, rect: Rect, index: usize, name: &str, color: Color32, lit: bool, hovered: bool, progress: f32) {
    let p = ui.painter();
    let fill = if hovered { color.gamma_multiply(1.25) } else { color };
    p.rect_filled(rect, CornerRadius::same(8), fill);
    if lit {
        let bar = Rect::from_min_size(pos2(rect.min.x, rect.max.y - 6.0), vec2(rect.width() * progress.clamp(0.0, 1.0), 6.0));
        p.rect_filled(bar, CornerRadius::same(3), Color32::WHITE.gamma_multiply(0.85));
        p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(2.5, theme::TEXT_HEADER), StrokeKind::Inside);
    } else {
        p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.0, theme::BORDER_NODE), StrokeKind::Inside);
    }
    if index < 9 {
        p.text(rect.min + vec2(7.0, 5.0), Align2::LEFT_TOP, (index + 1).to_string(), FontId::monospace(12.0), Color32::WHITE.gamma_multiply(0.7));
    }
    let chars = ((rect.width() / 8.0) as usize).max(4);
    let size = (rect.width() * 0.16).clamp(12.0, 20.0);
    p.text(rect.center() + vec2(0.0, 4.0), Align2::CENTER_CENTER, theme::truncate(name, chars), FontId::proportional(size), Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Command, Cue, FadeCurve};

    #[test]
    fn go_walks_the_cue_list_and_stops_at_the_end() {
        assert_eq!(next_cue_index(None, 3), Some(0));
        assert_eq!(next_cue_index(Some(0), 3), Some(1));
        assert_eq!(next_cue_index(Some(2), 3), None);
        assert_eq!(next_cue_index(None, 0), None);
    }

    #[test]
    fn back_stops_on_the_first_cue() {
        assert_eq!(previous_cue_index(None), None);
        assert_eq!(previous_cue_index(Some(0)), None);
        assert_eq!(previous_cue_index(Some(2)), Some(1));
    }

    #[test]
    fn the_fade_to_black_moves_at_a_constant_speed_and_stops_on_its_goal() {
        assert!((step_black(0.0, 1.0, 0.5, 2.0) - 0.25).abs() < 1e-6);
        assert_eq!(step_black(0.9, 1.0, 5.0, 2.0), 1.0, "does not overshoot");
        assert!((step_black(1.0, 0.0, 1.0, 4.0) - 0.75).abs() < 1e-6);
        assert_eq!(step_black(0.3, 1.0, 0.016, 0.0), 1.0, "no duration: at once");
        assert_eq!(step_black(0.3, 1.0, f32::NAN, 2.0), 1.0);
    }

    #[test]
    fn the_black_key_alternates_and_follows_a_fade_in_progress() {
        assert_eq!(next_black_goal(0.0, None), 1.0);
        assert_eq!(next_black_goal(1.0, None), 0.0);
        assert_eq!(next_black_goal(0.4, Some(1.0)), 0.0, "going black: the next press goes back");
        assert_eq!(next_black_goal(0.9, Some(0.0)), 1.0, "coming back: the next press goes black");
    }

    #[test]
    fn the_black_key_fades_over_the_chosen_time() {
        let mut view = PerformanceView { fade: 2.0, ..PerformanceView::default() };
        let mut history = History::new(Graph::new());
        let mut cues = CuePanel::default();
        let mut black = 0.0;
        view.run(Action::Black, &mut history, &mut cues, black).unwrap();
        assert!(view.animating());
        let t0 = Instant::now();
        view.tick(t0, &mut black);
        assert_eq!(black, 0.0, "the first tick only starts the clock");
        view.tick(t0 + Duration::from_secs(1), &mut black);
        assert!((black - 0.5).abs() < 1e-3);
        view.tick(t0 + Duration::from_secs(3), &mut black);
        assert_eq!(black, 1.0);
        assert!(!view.animating());
        view.cut(&mut black);
        assert_eq!(black, 0.0, "the cut is immediate");
    }

    #[test]
    fn the_midi_learn_is_locked_while_the_view_is_shown() {
        assert!(PerformanceView::default().learning_allowed());
        let shown = PerformanceView { active: true, ..PerformanceView::default() };
        assert!(!shown.learning_allowed(), "no MIDI learn in the performance view");
    }

    #[test]
    fn pads_have_distinct_stable_colours() {
        assert_eq!(pad_color(PresetId(3)), pad_color(PresetId(3)));
        assert_ne!(pad_color(PresetId(1)), pad_color(PresetId(2)));
    }

    fn history_with_presets(names: &[&str]) -> History {
        let mut h = History::new(Graph::new());
        let n = h.apply(Command::AddNode { kind: "channels.counter".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        for name in names {
            h.apply(Command::CapturePreset { name: (*name).into(), nodes: vec![n] }).unwrap();
        }
        h
    }

    #[test]
    fn a_cue_is_named_by_its_label_or_its_preset() {
        let mut h = history_with_presets(&["Intro", "Drop"]);
        let mut last = Cue::new(PresetId(2), 1.0, FadeCurve::Smooth);
        last.label = "Final".into();
        h.apply(Command::SetCues { cues: vec![Cue::new(PresetId(1), 1.0, FadeCurve::Smooth), last] }).unwrap();
        assert_eq!(cue_title(h.graph(), 0).as_deref(), Some("Intro"));
        assert_eq!(cue_title(h.graph(), 1).as_deref(), Some("Final"));
        assert_eq!(cue_title(h.graph(), 2), None);
    }

    #[test]
    fn a_pad_key_beyond_the_presets_does_nothing_and_a_pad_lights_while_it_fades() {
        let mut h = history_with_presets(&["A", "B"]);
        let mut cues = CuePanel::default();
        let mut view = PerformanceView::default();
        let revision = h.graph().revision();
        view.run(Action::Pad(5), &mut h, &mut cues, 0.0).unwrap();
        assert_eq!(h.graph().revision(), revision);
        assert_eq!(view.lit(h.graph(), &cues), None);
        view.run(Action::Pad(1), &mut h, &mut cues, 0.0).unwrap();
        assert_eq!(view.recalled, Some(PresetId(2)));
    }

    #[test]
    fn toggling_the_view_flips_it_and_the_state_is_remembered_only_when_it_changes() {
        let mut panels = PanelsWindow::default();
        let mut view = PerformanceView::default();
        assert!(view.changed(&panels).is_some(), "the first state is new");
        assert!(view.changed(&panels).is_none());
        panels.triggers_for_test().learning = Some((projekt_graph::PanelId(1), projekt_graph::WidgetId(1)));
        view.toggle(&mut panels);
        assert!(view.active);
        assert!(panels.triggers_for_test().learning.is_none(), "entering the view cancels a pad's learning");
        assert_eq!(view.changed(&panels).map(|s| s.active), Some(true));
        let restored = PerformanceView::restore(Stored { active: true, output: Some(4), panel: Some(2), fade: Some(99.0) }, &mut panels);
        assert!(restored.active);
        assert_eq!(restored.output, Some(NodeId(4)));
        assert_eq!(restored.fade, FADE_MAX);
        assert_eq!(panels.selected_panel(), Some(projekt_graph::PanelId(2)));
    }

    #[test]
    fn the_shown_output_falls_back_to_the_first_one() {
        let outputs = vec![(NodeId(1), "a".to_string()), (NodeId(2), "b".to_string())];
        let mut view = PerformanceView::default();
        assert_eq!(view.shown_output(&outputs), Some(NodeId(1)));
        view.output = Some(NodeId(2));
        assert_eq!(view.shown_output(&outputs), Some(NodeId(2)));
        view.output = Some(NodeId(9));
        assert_eq!(view.shown_output(&outputs), Some(NodeId(1)));
        assert_eq!(view.shown_output(&[]), None);
    }
}
