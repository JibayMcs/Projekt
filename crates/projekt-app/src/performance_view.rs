//! The performance view: plays a set from the user's own control panels.
//!
//! It replaces the graph editor in the main window (the output windows keep running; the
//! application hides the menu, the tool bar and the status bar while it is shown, F10 and the exit
//! button of the bar leave it). It draws one thin bar (padlock, current and next cue with the fade
//! progress, GO and Back, Master black and cut with the duration, output choice, one group of
//! indicators, preview toggle, full screen, exit) and, below, the control panels on the whole
//! width next to a resizable, collapsible preview of the chosen output. Presets and cues are played
//! by the widgets of the panels and by the bar; the keys 1 to 9 recall the presets in the order of
//! the project. It reuses the existing bricks: the cue player of `cues_panel`, the panels of
//! `panels`, the black of `master::Remote`. Nothing here edits the structure of the graph; the
//! application also refuses the structural actions while the view is shown (see `App::run`), and
//! the panels never leave play mode here.
//!
//! - [`keys`]: keyboard routing, key to [`keys::Action`] (pure, tested);
//! - [`layout`]: the preview column and the panels area (pure, tested);
//! - [`game`]: the game panel built from the presets and cues (pure, tested);
//! - [`store`]: what is remembered between launches (the preferences, see its documentation).

pub mod game;
pub mod keys;
pub mod layout;
pub mod store;

use std::time::{Duration, Instant};

use egui::{Align, Align2, Color32, CornerRadius, FontId, Layout, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, ViewportCommand, pos2, vec2};
use projekt_engine::Engine;
use projekt_engine::cues::CueAction;
use projekt_graph::{Command, Graph, History, NodeId, PresetId};
use projekt_i18n::t;

use crate::cues_panel::CuePanel;
use crate::midi_learn::MidiLearn;
use crate::panels::{PanelsWindow, values};
use crate::theme;
use keys::Action;
use store::Stored;

/// Gap between the blocks (points): the gutter of the panel grid, so the preview, the panels and
/// the cells are spaced alike.
const GAP: f32 = theme::GUTTER;
/// Longest cue name written in the bar (characters); the full name is in its tooltip.
const BAR_NAME: usize = 16;
/// Widest card of the screen shown when the project has no panel (points).
const CARD_WIDTH: f32 = 520.0;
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
    /// The user confirmed the creation of the game panel (the app runs `Act::CreateGamePanel`).
    pub create_game_panel: bool,
}

/// State of the performance view.
pub struct PerformanceView {
    /// The view replaces the editor.
    pub active: bool,
    /// Output shown in the preview (the first one when it is gone or unset).
    pub output: Option<NodeId>,
    /// The preview column is shown.
    pub preview_open: bool,
    /// Share of the width taken by the preview column.
    pub preview_fraction: f32,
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
        Self { active: false, output: None, preview_open: true, preview_fraction: layout::PREVIEW_DEFAULT, fade: FADE_DEFAULT, goal: None, last_tick: None, saved: Stored::default() }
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
            preview_open: stored.preview_open.unwrap_or(true),
            preview_fraction: stored.preview_width.map_or(layout::PREVIEW_DEFAULT, layout::clamp_fraction),
            saved: stored,
            ..Self::default()
        }
    }

    /// The state to remember now.
    pub fn stored(&self, panels: &PanelsWindow) -> Stored {
        Stored {
            active: self.active,
            output: self.output.map(|n| n.0),
            panel: panels.selected_panel().map(|p| p.0),
            fade: Some(self.fade),
            preview_open: Some(self.preview_open),
            preview_width: Some(self.preview_fraction),
        }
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
    /// The pad lit in the panels follows the preset fading in (see [`CuePlayer::fading_preset`]),
    /// whatever started the fade: nothing to light here.
    ///
    /// [`CuePlayer::fading_preset`]: projekt_engine::cues::CuePlayer::fading_preset
    pub fn run(&mut self, action: Action, history: &mut History, cues: &mut CuePanel, black: f32) -> Result<(), String> {
        match action {
            Action::Toggle => Ok(()),
            Action::Go => {
                cues.trigger(history, CueAction::Next).map(|_| ())
            }
            Action::Back => {
                cues.trigger(history, CueAction::Previous).map(|_| ())
            }
            Action::Pad(i) => {
                let Some(id) = history.graph().show().presets().get(i).map(|p| p.id) else { return Ok(()) };
                let (fade, curve) = values::pad_fade(history.graph().show().cues(), id);
                cues.trigger(history, CueAction::Recall { preset: id, fade, curve }).map(|_| ())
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

    /// Draws the view in `ui` (the whole central area) and plays what is asked.
    ///
    /// One thin bar on top, then the user's control panels on the whole remaining width, next to a
    /// resizable, collapsible preview of the chosen output (see [`layout::split`]).
    pub fn show(&mut self, ui: &mut Ui, env: &mut Env) -> Outcome {
        let mut out = Outcome::default();
        let mut asked: Vec<Action> = Vec::new();
        self.bar(ui, env, &mut asked, &mut out);
        ui.add_space(GAP);
        let area = ui.available_rect_before_wrap();
        let regions = layout::split(area, GAP, self.preview_open, self.preview_fraction);
        if let (Some(preview), Some(handle)) = (regions.preview, regions.handle) {
            ui.scope_builder(UiBuilder::new().max_rect(preview), |ui| {
                section(ui, &t!("perfview.preview.title"));
                let image = Rect::from_min_max(ui.cursor().min, preview.max);
                let image = self.preview(ui, image, env);
                ui.advance_cursor_after_rect(image);
                ui.add_space(GAP);
                cue_list(ui, env);
            });
            self.splitter(ui, handle, area);
        }
        ui.scope_builder(UiBuilder::new().max_rect(regions.panels), |ui| self.panels_area(ui, env, &mut out));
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

    /// The single thin bar: padlock, cues with GO and Back, Master black, output, indicators,
    /// then (right) the preview toggle, the full screen and the exit.
    fn bar(&mut self, ui: &mut Ui, env: &mut Env, asked: &mut Vec<Action>, out: &mut Outcome) {
        ui.horizontal(|ui| {
            ui.set_min_height(theme::CONTROL_HEIGHT);
            ui.label(RichText::new(egui_phosphor::regular::LOCK).color(theme::OK).size(theme::TEXT_HEADING))
                .on_hover_text(format!("{}\n{}", t!("perfview.lock.tooltip"), t!("perfview.keys_hint")));
            ui.separator();
            self.cues_bar(ui, env, asked);
            ui.separator();
            self.master_bar(ui, env, asked);
            // The choice only matters with several outputs: the bar stays thin otherwise.
            if env.outputs.len() > 1 {
                ui.separator();
                self.output_choice(ui, env);
            }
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
                let (icon, tip) = if self.preview_open {
                    (egui_phosphor::regular::SIDEBAR_SIMPLE, t!("perfview.preview.hide"))
                } else {
                    (egui_phosphor::regular::MONITOR_PLAY, t!("perfview.preview.show"))
                };
                if theme::icon_button(ui, icon, &tip).clicked() {
                    self.preview_open = !self.preview_open;
                }
                ui.separator();
                self.indicators(ui, env);
            });
        });
    }

    /// Current and next cue (the progress of the fade under the current one), Back and GO.
    fn cues_bar(&self, ui: &mut Ui, env: &Env, asked: &mut Vec<Action>) {
        let g = env.history.graph();
        let status = env.cues.player.status(g);
        let next = next_cue_index(status.current, status.count);
        let name = |i: Option<usize>| i.and_then(|i| cue_title(g, i)).unwrap_or_else(|| t!("perfview.cues.none"));
        // A label and its value sit closer than two groups.
        let pair = |ui: &mut Ui, label: String, value: String, strong: bool| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = theme::SPACE_XS;
                ui.label(RichText::new(label).color(theme::TEXT_SOFT));
                let short = theme::truncate(&value, BAR_NAME);
                let text = if strong { RichText::new(&short).strong().color(theme::TEXT_HEADER) } else { RichText::new(&short) };
                let r = ui.label(text);
                if short != value {
                    r.on_hover_text(value);
                }
            })
            .response
        };
        let current = pair(ui, t!("perfview.cues.current"), name(status.current), true);
        // The progress of the fade, only while a fade runs: a line under the current cue, so the
        // bar does not change width.
        if status.fading {
            let line = Rect::from_min_size(pos2(current.rect.left(), current.rect.bottom() + theme::SPACE_2XS), vec2(current.rect.width(), theme::SPACE_2XS));
            ui.painter().rect_filled(line, CornerRadius::ZERO, theme::BACKGROUND_HOLLOW);
            let filled = Rect::from_min_size(line.min, vec2(line.width() * status.progress.clamp(0.0, 1.0), line.height()));
            ui.painter().rect_filled(filled, CornerRadius::ZERO, theme::ACCENT);
        }
        pair(ui, t!("perfview.cues.next"), name(next), false);
        let back = egui::Button::new(format!("{} {}", egui_phosphor::regular::SKIP_BACK, t!("perfview.cues.back")));
        if ui.add_enabled(previous_cue_index(status.current).is_some(), back).clicked() {
            asked.push(Action::Back);
        }
        let go = egui::Button::new(RichText::new(format!("{} {}", egui_phosphor::regular::PLAY, t!("perfview.cues.go"))).strong()).fill(theme::ACCENT.gamma_multiply(0.45));
        if ui.add_enabled(next.is_some(), go).clicked() {
            asked.push(Action::Go);
        }
    }

    /// Master black (fade and cut) and the duration of the fade.
    fn master_bar(&mut self, ui: &mut Ui, env: &mut Env, asked: &mut Vec<Action>) {
        let black = *env.black >= 0.5;
        let fade = egui::Button::new(t!("perfview.master.fade.label")).selected(black);
        if ui.add(fade).on_hover_text(t!("perfview.master.fade.tooltip")).clicked() {
            asked.push(Action::Black);
        }
        let cut = egui::Button::new(t!("perfview.master.cut.label")).selected(black && self.goal.is_none());
        if ui.add(cut).on_hover_text(t!("perfview.master.cut.tooltip")).clicked() {
            self.cut(env.black);
        }
        ui.add(egui::DragValue::new(&mut self.fade).range(0.0..=FADE_MAX).speed(0.1).fixed_decimals(1).suffix(" s")).on_hover_text(t!("perfview.master.time"));
    }

    /// Choice of the output shown in the preview.
    fn output_choice(&mut self, ui: &mut Ui, env: &Env) {
        let shown = self.shown_output(env.outputs);
        let text = env.outputs.iter().find(|(n, _)| Some(*n) == shown).map_or_else(|| t!("perfview.output.none"), |(_, p)| p.clone());
        let combo = egui::ComboBox::from_id_salt("perfview-output").selected_text(text).width(150.0).show_ui(ui, |ui| {
            for (n, path) in env.outputs {
                if ui.selectable_label(Some(*n) == shown, path).clicked() {
                    self.output = Some(*n);
                }
            }
        });
        combo.response.on_hover_text(t!("perfview.output.label"));
    }

    /// Output shown: the chosen one if it still exists, else the first.
    fn shown_output(&self, outputs: &[(NodeId, String)]) -> Option<NodeId> {
        self.output.filter(|n| outputs.iter().any(|(o, _)| o == n)).or_else(|| outputs.first().map(|(n, _)| *n))
    }

    /// The only group of indicators: frame rate, GPU cost, Ableton and MIDI (right to left).
    fn indicators(&self, ui: &mut Ui, env: &Env) {
        let heard = env.panels.midi_heard_at().filter(|t| t.elapsed() < MIDI_LIGHT);
        let color = if heard.is_some() { theme::OK } else { theme::BORDER_NODE };
        indicator(ui, color, &t!("perfview.midi.label"), &t!("perfview.midi.tooltip"));
        if let Some(t) = heard {
            ui.ctx().request_repaint_after(MIDI_LIGHT.saturating_sub(t.elapsed()));
        }
        ui.separator();
        // Ableton: a light of the colour of its state and a short name; the state in words is in
        // the tooltip, so the bar fits a 1280 point wide window.
        let (text, color) = &env.info.ableton;
        indicator(ui, *color, &t!("perfview.ableton.label"), &format!("{text}\n{}", t!("perfview.ableton.tooltip")));
        ui.separator();
        let gpu = match env.info.gpu_ms {
            Some(ms) => RichText::new(t!("perfview.gpu.value", ms = format!("{ms:.1}"))).color(crate::performance::color_part(crate::performance::part_budget(ms))),
            None => RichText::new(t!("perfview.gpu.none")).color(theme::TEXT_SOFT),
        };
        ui.label(gpu.monospace()).on_hover_text(t!("perfview.gpu.tooltip"));
        ui.separator();
        ui.label(RichText::new(t!("perfview.fps.value", fps = format!("{:.0}", env.engine.output_frame_rate()))).monospace()).on_hover_text(t!("perfview.fps.tooltip", ui = format!("{:.0}", env.info.fps)));
    }

    /// Drag handle between the preview and the panels: resizes the preview.
    fn splitter(&mut self, ui: &mut Ui, handle: Rect, area: Rect) {
        let resp = ui.interact(handle, ui.scope_id().with("perfview-splitter"), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if let (true, Some(p)) = (resp.dragged(), resp.interact_pointer_pos()) {
            self.preview_fraction = layout::fraction_for(area, p.x);
        }
        let color = if resp.hovered() || resp.dragged() { theme::ACCENT } else { theme::BORDER };
        ui.painter().rect_filled(Rect::from_center_size(handle.center(), vec2(theme::STROKE_STRONG, handle.height())), CornerRadius::ZERO, color);
    }

    /// Draws the preview at the top of `area`; returns the rectangle of the image.
    fn preview(&self, ui: &Ui, area: Rect, env: &Env) -> Rect {
        let p = ui.painter_at(area);
        let shown = self.shown_output(env.outputs);
        match shown.and_then(|n| (env.texture)(n).map(|t| (n, t))) {
            Some((n, texture)) => {
                let (w, h) = env.engine.size(n).unwrap_or(env.engine.resolution());
                let rect = layout::fit_top(area, w as f32 / h.max(1) as f32);
                p.rect_filled(rect, CornerRadius::same(theme::RADIUS), Color32::BLACK);
                p.image(texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                // The Master black veils the preview as it veils the output windows.
                if *env.black > 0.0 {
                    p.rect_filled(rect, 0.0, Color32::from_black_alpha((*env.black * 255.0).round() as u8));
                }
                p.rect_stroke(rect, CornerRadius::same(theme::RADIUS), Stroke::new(theme::STROKE, theme::BORDER), StrokeKind::Inside);
                rect
            }
            None => {
                let rect = layout::fit_top(area, 16.0 / 9.0);
                p.rect_filled(rect, CornerRadius::same(theme::RADIUS), Color32::BLACK);
                p.text(rect.center(), Align2::CENTER_CENTER, t!("perfview.preview.empty"), FontId::proportional(theme::TEXT_BODY), theme::TEXT_SOFT);
                p.rect_stroke(rect, CornerRadius::same(theme::RADIUS), Stroke::new(theme::STROKE, theme::BORDER), StrokeKind::Inside);
                rect
            }
        }
    }

    /// The user's control panels (tabs when there are several) on the whole remaining area.
    fn panels_area(&mut self, ui: &mut Ui, env: &mut Env, out: &mut Outcome) {
        if env.history.graph().panels().is_empty() {
            no_panel(ui, out);
            return;
        }
        // Play mode only: the panels never learn a control here (see `PanelsWindow::embedded`).
        // The panel fits whole in the area (see `PanelsWindow::embedded`): no scrolling.
        // The panel's name as the title of the column, level with the preview's title (several
        // panels: the tabs of `embedded` choose between them instead).
        if env.history.graph().panels().len() == 1 {
            section(ui, &env.history.graph().panels()[0].name);
        }
        let mut panel_env = crate::panels::Env { history: &mut *env.history, engine: env.engine, cues: &mut *env.cues, learn: &mut *env.learn, gesture: env.gesture, learn_allowed: false };
        out.errors.extend(env.panels.embedded(ui, &mut panel_env));
    }
}

/// Place of a cue of the list relative to the cue player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CueMark {
    Current,
    /// The one GO plays.
    Next,
    Other,
}

/// Mark of the cue at `index` when the player is at `current` in a list of `count` cues.
pub fn cue_mark(index: usize, current: Option<usize>, count: usize) -> CueMark {
    if current == Some(index) {
        CueMark::Current
    } else if next_cue_index(current, count) == Some(index) {
        CueMark::Next
    } else {
        CueMark::Other
    }
}

/// Fade of a cue as shown in the list: its duration in seconds, or "cut" without fade.
pub fn fade_text(seconds: f32) -> String {
    if seconds > 0.0 { t!("perfview.cues.fade", s = format!("{seconds:.1}")) } else { t!("perfview.cues.cut") }
}

/// Title of a column of the view (the preview, the cues, the panel): the section title of the
/// chart, without the space above it, so that the columns start level with each other.
fn section(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).size(theme::TEXT_SECTION).strong().color(theme::TEXT_SOFT));
}

/// One indicator of the bar: a light of `color`, then its name; `tooltip` on both.
fn indicator(ui: &mut Ui, color: Color32, name: &str, tooltip: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = theme::SPACE_XS;
        let (rect, _) = ui.allocate_exact_size(vec2(theme::SPACE_M, theme::SPACE_M), Sense::hover());
        ui.painter().circle_filled(rect.center(), theme::SPACE_XS, color);
        ui.label(RichText::new(name).color(theme::TEXT_SOFT));
    })
    .response
    .on_hover_text(tooltip);
}

/// The cue list under the preview: every cue with its name and fade, the current one highlighted,
/// the next one (the one GO plays) marked by its arrow only. Display only: GO, Back and the keys
/// play the cues.
fn cue_list(ui: &mut Ui, env: &Env) {
    let g = env.history.graph();
    let status = env.cues.player.status(g);
    section(ui, &t!("perfview.cues.list"));
    if status.count == 0 {
        ui.label(RichText::new(t!("perfview.cues.empty")).color(theme::TEXT_SOFT));
        return;
    }
    egui::ScrollArea::vertical().id_salt("perfview-cue-list").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = theme::SPACE_2XS;
        for (i, cue) in g.show().cues().iter().enumerate() {
            let mark = cue_mark(i, status.current, status.count);
            let fill = if mark == CueMark::Current { theme::ACCENT.gamma_multiply(0.35) } else { Color32::TRANSPARENT };
            let row = egui::Frame::new().fill(fill).corner_radius(theme::RADIUS_SMALL).inner_margin(theme::margin_xy(theme::SPACE_S, theme::SPACE_2XS)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let glyph = match mark {
                        CueMark::Current => egui_phosphor::regular::PLAY,
                        CueMark::Next => egui_phosphor::regular::CARET_RIGHT,
                        CueMark::Other => "",
                    };
                    // The mark in a slot of its own: the numbers stay aligned.
                    ui.add_sized(vec2(theme::TEXT_BODY, theme::TEXT_BODY * crate::panels::play::LINE), egui::Label::new(RichText::new(glyph).color(theme::ACCENT)));
                    ui.label(RichText::new((i + 1).to_string()).color(theme::TEXT_SOFT));
                    let title = cue_title(g, i).unwrap_or_default();
                    let text = RichText::new(&title);
                    let text = if mark == CueMark::Current { text.strong().color(theme::TEXT_HEADER) } else { text };
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(fade_text(cue.fade)).color(theme::TEXT_SOFT));
                        // The name takes the rest of the row, cut with "…" (full name on hover).
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(egui::Label::new(text).truncate());
                        });
                    });
                });
            });
            let tip = match mark {
                CueMark::Current => Some(t!("perfview.cues.current_tooltip")),
                CueMark::Next => Some(t!("perfview.cues.next_tooltip")),
                CueMark::Other => None,
            };
            if let Some(tip) = tip {
                row.response.on_hover_text(tip);
            }
        }
    });
}

/// The command that creates the game panel from the presets and cues of `graph`. It is one
/// `Command::AddPanel`: a panel is added, never a node or a link.
pub fn game_panel_command(graph: &Graph) -> Command {
    let presets: Vec<(PresetId, &str)> = graph.show().presets().iter().map(|p| (p.id, p.name.as_str())).collect();
    let hint = t!("panels.game.hint");
    Command::AddPanel { panel: game::build(&t!("panels.game.name"), &hint, &presets, graph.show().cues().len()) }
}

/// No control panel yet: says in one sentence what a panel is and offers to create a game panel.
/// The creation is the one documented exception to the lock (it adds a panel only). Undo is refused
/// in this view, so the button first asks for a confirmation; the creation itself goes through the
/// named `Act::CreateGamePanel`, which `App::run` lets through explicitly.
fn no_panel(ui: &mut Ui, out: &mut Outcome) {
    let ask = ui.scope_id().with("perfview-game-confirm");
    let asking = ui.data(|d| d.get_temp::<bool>(ask)).unwrap_or(false);
    // One card, centred at the top of the panels area: what a panel is, then the action (and its
    // confirmation), the buttons at the right of the card as in a dialog.
    // The column has its title, as the preview's, so that the card starts level with the image.
    section(ui, &t!("panels.window.title"));
    let area = ui.available_rect_before_wrap();
    let width = area.width().min(CARD_WIDTH);
    let card = Rect::from_min_size(pos2(area.center().x - width / 2.0, area.top()), vec2(width, 0.0));
    ui.scope_builder(UiBuilder::new().max_rect(Rect::from_min_max(card.min, pos2(card.max.x, area.max.y))), |ui| {
        theme::frame_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(t!("panels.intro"));
            ui.add_space(theme::SPACE_M);
            if asking {
                ui.label(RichText::new(t!("panels.game.confirm.question")).color(theme::TEXT_SOFT));
                ui.add_space(theme::SPACE_M);
            }
            let row = vec2(ui.available_width(), theme::CONTROL_HEIGHT);
            ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                if asking {
                    if ui.add(egui::Button::new(t!("panels.game.confirm.yes")).fill(theme::ACCENT.gamma_multiply(0.45))).clicked() {
                        out.create_game_panel = true;
                        ui.data_mut(|d| d.insert_temp(ask, false));
                    }
                    if ui.button(t!("panels.game.confirm.no")).clicked() {
                        ui.data_mut(|d| d.insert_temp(ask, false));
                    }
                } else {
                    let create = egui::Button::new(format!("{} {}", egui_phosphor::regular::PLUS, t!("panels.game.create"))).fill(theme::ACCENT.gamma_multiply(0.45));
                    if ui.add(create).clicked() {
                        ui.data_mut(|d| d.insert_temp(ask, true));
                    }
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Cue, FadeCurve, ParamValue};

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
    fn the_cue_list_marks_the_current_and_the_next_cue() {
        assert_eq!(cue_mark(0, None, 3), CueMark::Next, "before any GO, the first cue is next");
        assert_eq!(cue_mark(1, None, 3), CueMark::Other);
        assert_eq!(cue_mark(1, Some(1), 3), CueMark::Current);
        assert_eq!(cue_mark(2, Some(1), 3), CueMark::Next);
        assert_eq!(cue_mark(0, Some(1), 3), CueMark::Other);
        assert_eq!(cue_mark(2, Some(2), 3), CueMark::Current, "at the end, no next cue");
        assert!(fade_text(2.5).contains("2.5"));
        assert_ne!(fade_text(0.0), fade_text(0.5));
    }

    #[test]
    fn a_pad_key_beyond_the_presets_does_nothing() {
        let mut h = history_with_presets(&["A", "B"]);
        let mut cues = CuePanel::default();
        let mut view = PerformanceView::default();
        let revision = h.graph().revision();
        view.run(Action::Pad(5), &mut h, &mut cues, 0.0).unwrap();
        assert_eq!(h.graph().revision(), revision);
        assert_eq!(cues.player.fading_preset(), None, "no pad lit");
    }

    #[test]
    fn a_pad_key_recalls_its_preset_and_lights_its_pad() {
        let mut h = History::new(Graph::new());
        let n = h.apply(Command::AddNode { kind: "channels.counter".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        let set = |h: &mut History, value: i32| h.apply(Command::SetParam { node: n, param: "modulo".into(), value: ParamValue::Int(value) }).unwrap();
        // Preset 1 (A) at modulo 0, preset 2 (B) at modulo 7, then the live value moves to 3.
        h.apply(Command::CapturePreset { name: "A".into(), nodes: vec![n] }).unwrap();
        set(&mut h, 7);
        h.apply(Command::CapturePreset { name: "B".into(), nodes: vec![n] }).unwrap();
        set(&mut h, 3);
        let modulo = |h: &History| h.graph().node(n).and_then(|node| node.params.get("modulo").cloned());
        assert_eq!(modulo(&h), Some(ParamValue::Int(3)));

        let mut cues = CuePanel::default();
        let mut view = PerformanceView::default();
        view.run(Action::Pad(1), &mut h, &mut cues, 0.0).unwrap();
        assert_eq!(modulo(&h), Some(ParamValue::Int(7)), "key 2 recalls preset 2");
        assert_eq!(cues.player.fading_preset(), Some(PresetId(2)), "its pad lights up while it fades");
    }

    /// Two presets A (modulo 0) and B (modulo 7), the cue list B then A with fades, the live value
    /// at 3.
    fn history_with_cues() -> History {
        let mut h = History::new(Graph::new());
        let n = h.apply(Command::AddNode { kind: "channels.counter".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        let set = |h: &mut History, value: i32| h.apply(Command::SetParam { node: n, param: "modulo".into(), value: ParamValue::Int(value) }).unwrap();
        h.apply(Command::CapturePreset { name: "A".into(), nodes: vec![n] }).unwrap();
        set(&mut h, 7);
        h.apply(Command::CapturePreset { name: "B".into(), nodes: vec![n] }).unwrap();
        set(&mut h, 3);
        let cues = vec![Cue::new(PresetId(2), 5.0, FadeCurve::Linear), Cue::new(PresetId(1), 5.0, FadeCurve::Linear)];
        h.apply(Command::SetCues { cues }).unwrap();
        h
    }

    #[test]
    fn go_lights_the_pad_of_the_preset_it_fades_to() {
        let mut h = history_with_cues();
        let mut cues = CuePanel::default();
        let mut view = PerformanceView::default();
        view.run(Action::Go, &mut h, &mut cues, 0.0).unwrap();
        assert_eq!(cues.player.fading_preset(), Some(PresetId(2)), "GO to the first cue lights the pad of B");
        view.run(Action::Go, &mut h, &mut cues, 0.0).unwrap();
        assert_eq!(cues.player.fading_preset(), Some(PresetId(1)), "the next GO lights the pad of A");
        view.run(Action::Back, &mut h, &mut cues, 0.0).unwrap();
        assert_eq!(cues.player.fading_preset(), Some(PresetId(2)), "back lights the pad of B again");
    }

    #[test]
    fn a_go_after_a_recall_lights_the_pad_of_the_go() {
        let mut h = history_with_cues();
        let mut cues = CuePanel::default();
        let mut view = PerformanceView::default();
        view.run(Action::Pad(0), &mut h, &mut cues, 0.0).unwrap();
        assert_eq!(cues.player.fading_preset(), Some(PresetId(1)), "key 1 lights the pad of A");
        view.run(Action::Go, &mut h, &mut cues, 0.0).unwrap();
        assert_eq!(cues.player.fading_preset(), Some(PresetId(2)), "the GO to B takes the light from A");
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
        let restored = PerformanceView::restore(Stored { active: true, output: Some(4), panel: Some(2), fade: Some(99.0), preview_open: Some(false), preview_width: Some(0.4) }, &mut panels);
        assert!(restored.active);
        assert_eq!(restored.output, Some(NodeId(4)));
        assert_eq!(restored.fade, FADE_MAX);
        assert!(!restored.preview_open);
        assert_eq!(restored.preview_fraction, 0.4);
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

    #[test]
    fn each_pad_of_the_game_panel_sits_in_its_cell_and_lights_with_its_key() {
        let mut h = history_with_cues();
        h.apply(game_panel_command(h.graph())).unwrap();
        let presets: Vec<PresetId> = h.graph().show().presets().iter().map(|p| p.id).collect();
        let panel = h.graph().panels()[0].clone();
        let pads: Vec<_> = panel.widgets.iter().filter(|w| w.kind == projekt_graph::WidgetKind::PresetPad).collect();
        assert_eq!(pads.len(), presets.len(), "one pad per preset");
        let mut cues = CuePanel::default();
        let mut view = PerformanceView::default();
        for (i, (pad, preset)) in pads.iter().zip(&presets).enumerate() {
            assert_eq!(pad.target, Some(projekt_graph::WidgetTarget::Preset { preset: *preset }), "pad {i} plays preset {i}");
            assert_eq!(pad.cell, [(i as u32 % 4) * 2, (i as u32 / 4) * 2], "pad {i} in project order");
            // Key i+1 recalls the preset of pad i: that pad is the one lit.
            view.run(Action::Pad(i), &mut h, &mut cues, 0.0).unwrap();
            assert_eq!(cues.player.fading_preset(), Some(*preset), "key {} lights pad {i}", i + 1);
        }
        let row = presets.len().div_ceil(4) as u32 * 2;
        let tail: Vec<_> = panel.widgets.iter().skip(pads.len()).map(|w| (w.kind, w.cell)).collect();
        assert_eq!(tail, vec![(projekt_graph::WidgetKind::CueBack, [0, row]), (projekt_graph::WidgetKind::CueGo, [2, row])], "back and GO under the pads");
    }
}
