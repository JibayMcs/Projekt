//! Editor of the phrases of a `texture.subtitles`: list, timeline with draggable blocks, playhead
//! buttons, global shift and live "tap" mode. It reads the .srt/.lrc file of the node, edits the
//! phrases in memory and rewrites the file on "Save" (the node reloads it by itself).
//!
//! The pure editing operations (move, stretch, shift, tap, writing) live in
//! `projekt_engine::subtitles`, where they are tested without a window. This file holds the
//! drawing and the state of the windows: one editor per node.
//!
//! Undo/redo: the edits are made on the file, not on the graph, so the project history cannot
//! hold them. Each editor keeps its own stack, driven by Ctrl+Z / Ctrl+Shift+Z while the pointer
//! is over the editor (see [`Editors::handle_undo_keys`]).

use std::collections::BTreeMap;
use std::path::PathBuf;

use egui::{Align2, Color32, FontId, Id, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use projekt_engine::subtitles::{self, Cue, Document, Format, MIN_DURATION, Tap};
use projekt_graph::NodeId;

use crate::theme;

/// Height of the time ruler, and of one lane of the timeline (points).
const RULER: f32 = 22.0;
const LANE: f32 = 34.0;
/// Width of the edge of a block that stretches it instead of moving it (points).
const EDGE: f32 = 6.0;
/// Undo steps kept per editor.
const UNDO_DEPTH: usize = 200;
/// A key held less than this is a "toggle" tap: the phrase stays open until the end mark.
const HOLD_SECONDS: f64 = 0.2;
/// Zoom limits, in points per second.
const ZOOM: std::ops::RangeInclusive<f32> = 2.0..=1500.0;

/// What an editor needs from the application on each frame.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub name: String,
    /// `file` parameter of the node, as written.
    pub file: String,
    pub folder: Option<PathBuf>,
    /// `max_duration` of the node (LRC files).
    pub max_duration: f64,
    /// Position read in the file on the last frame, `offset` included (seconds).
    pub playhead: Option<f64>,
    /// Tempo in BPM when it is known (transport of Ableton, or the `tempo` parameter).
    pub tempo: Option<f64>,
    pub beats_per_bar: u32,
    /// `offset` of the node (seconds): file time = transport time + offset.
    pub offset: f64,
    /// The position comes from the Ableton transport: times are also shown as bars.beats.
    pub transport: bool,
}

/// Beats since the transport start for the file time `t`.
pub fn beats_of(t: f64, tempo: f64, offset: f64) -> f64 {
    (t - offset) * tempo / 60.0
}

/// File time of the transport position `beats`.
pub fn time_of(beats: f64, tempo: f64, offset: f64) -> f64 {
    beats * 60.0 / tempo + offset
}

/// `bar.beat.hundredths` (bars and beats from 1) of a position in beats.
pub fn bars_text(beats: f64, per_bar: u32) -> String {
    let per_bar = f64::from(per_bar.max(1));
    let bar = (beats / per_bar).floor();
    let in_bar = beats - bar * per_bar;
    let beat = in_bar.floor();
    let hundredths = ((in_bar - beat) * 100.0).floor() as i64;
    format!("{}.{}.{:02}", bar as i64 + 1, beat as i64 + 1, hundredths)
}

/// `t` brought to the grid of `step` beats when the tempo is known.
pub fn snap_time(t: f64, env: &Env, step_beats: f64) -> f64 {
    match env.tempo {
        Some(bpm) if bpm > 0.0 => {
            time_of(subtitles::snap(beats_of(t, bpm, env.offset), Some(step_beats)), bpm, env.offset)
        }
        _ => t,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Grab {
    Move,
    Start,
    End,
}

#[derive(Clone, Copy, Debug)]
struct Drag {
    index: usize,
    grab: Grab,
    /// Pointer time minus start, for a move.
    offset: f64,
}

/// Block under `x` (screen) among `blocks` (index, left, right), topmost last; and the part hit.
fn hit(blocks: &[(usize, f32, f32)], x: f32) -> Option<(usize, Grab)> {
    blocks.iter().rev().find(|(_, l, r)| x >= *l - 2.0 && x <= *r + 2.0).map(|(i, l, r)| {
        let edge = EDGE.min((r - l) / 3.0);
        let region = if x <= l + edge {
            Grab::Start
        } else if x >= r - edge {
            Grab::End
        } else {
            Grab::Move
        };
        (*i, region)
    })
}

/// Result of one frame of an editor.
#[derive(Default)]
pub struct Outcome {
    pub close: bool,
    /// Messages for the user (saved, error...).
    pub notes: Vec<String>,
}

/// One open editor.
pub struct SubtitlesEditor {
    doc: Result<Document, String>,
    /// `file` parameter the document was loaded from.
    loaded_file: String,
    cues: Vec<Cue>,
    /// The phrases as last read or written, to know whether something is unsaved.
    saved: Vec<Cue>,
    undo: Vec<Vec<Cue>>,
    redo: Vec<Vec<Cue>>,
    /// An edit gesture (drag, typing) already made its undo step.
    gesture_open: bool,
    selected: Option<usize>,
    drag: Option<Drag>,
    /// Left edge of the timeline (seconds) and zoom (points per second).
    view_start: f64,
    zoom: f32,
    fitted: bool,
    follow: bool,
    snap: bool,
    /// Grid in beats (1, 1/2, 1/4).
    grid: f64,
    shift: f64,
    tap_armed: bool,
    tap: Tap,
    tap_pressed_at: Option<f64>,
    /// Delay between the key and the sound it answers (ms): removed from the marks.
    latency_ms: f64,
    rect: Option<Rect>,
}

impl SubtitlesEditor {
    pub fn new(env: &Env) -> Self {
        let mut e = SubtitlesEditor {
            doc: Err(String::new()),
            loaded_file: String::new(),
            cues: vec![],
            saved: vec![],
            undo: vec![],
            redo: vec![],
            gesture_open: false,
            selected: None,
            drag: None,
            view_start: 0.0,
            zoom: 40.0,
            fitted: false,
            follow: true,
            snap: false,
            grid: 1.0,
            shift: 0.0,
            tap_armed: false,
            tap: Tap::default(),
            tap_pressed_at: None,
            latency_ms: 0.0,
            rect: None,
        };
        e.load(env);
        e
    }

    /// Reads the file again: the edits in memory are replaced (undoable).
    fn load(&mut self, env: &Env) {
        self.loaded_file = env.file.clone();
        match Document::load(&env.file, env.folder.as_deref(), env.max_duration) {
            Ok(doc) => {
                if !self.cues.is_empty() && self.cues != doc.cues {
                    self.push_undo(self.cues.clone());
                }
                self.cues = doc.cues.clone();
                self.saved = doc.cues.clone();
                self.doc = Ok(doc);
                self.selected = self.selected.filter(|i| *i < self.cues.len());
                self.tap = Tap::default();
                self.fitted = false;
            }
            Err(e) => self.doc = Err(e),
        }
    }

    fn push_undo(&mut self, cues: Vec<Cue>) {
        self.undo.push(cues);
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn dirty(&self) -> bool {
        self.cues != self.saved
    }

    pub fn undo(&mut self) {
        if let Some(previous) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.cues, previous));
            self.selected = self.selected.filter(|i| *i < self.cues.len());
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.cues, next));
            self.selected = self.selected.filter(|i| *i < self.cues.len());
        }
    }

    /// Writes the file (sorted by start), keeping its format; the node reloads it.
    fn save(&mut self) -> String {
        subtitles::order_by_start(&mut self.cues, None);
        self.selected = None;
        let Ok(doc) = &mut self.doc else { return String::new() };
        doc.cues = self.cues.clone();
        match doc.save() {
            Ok(()) => {
                self.saved = self.cues.clone();
                projekt_i18n::t!("subtitles.editor.saved", path = doc.path.display(), backup = doc.backup_path().display())
            }
            Err(e) => e,
        }
    }

    fn step_beats(&self) -> f64 {
        self.grid
    }

    /// Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y while the pointer is over this editor and no text is typed.
    fn handle_undo_keys(&mut self, ctx: &egui::Context) -> bool {
        let over = self.rect.zip(ctx.input(|i| i.pointer.hover_pos())).is_some_and(|(r, p)| r.contains(p));
        if !over || ctx.egui_wants_keyboard_input() {
            return false;
        }
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y) {
                self.redo();
                true
            } else if i.consume_key(Modifiers::COMMAND, Key::Z) {
                self.undo();
                true
            } else {
                false
            }
        })
    }

    /// Keys of the tap mode: `T` marks the start of the next phrase (and its end when released
    /// after a long press), `Y` marks the end of the open phrase.
    fn tap_keys(&mut self, ctx: &egui::Context, env: &Env) -> Vec<String> {
        let mut notes = vec![];
        if !self.tap_armed || ctx.egui_wants_keyboard_input() {
            return notes;
        }
        let Some(playhead) = env.playhead else { return notes };
        let t = (playhead - self.latency_ms / 1000.0).max(0.0);
        let events = ctx.input(|i| i.events.clone());
        let now = ctx.input(|i| i.time);
        for e in events {
            let egui::Event::Key { key, pressed, repeat, modifiers, .. } = e else { continue };
            if modifiers.command || modifiers.alt {
                continue;
            }
            match (key, pressed, repeat) {
                (Key::T, true, false) => {
                    if self.tap.start(&mut self.cues, t) {
                        self.selected = Some(self.tap.next - 1);
                        self.tap_pressed_at = Some(now);
                    } else {
                        notes.push(projekt_i18n::t!("subtitles.editor.tap_done"));
                    }
                }
                (Key::T, false, _) => {
                    // A long press is "start, then end on release"; a short one leaves it open.
                    if self.tap_pressed_at.take().is_some_and(|at| now - at >= HOLD_SECONDS) {
                        self.tap.end(&mut self.cues, t);
                    }
                }
                (Key::Y, true, false) => self.tap.end(&mut self.cues, t),
                _ => {}
            }
        }
        notes
    }

    fn time_at(&self, rect: Rect, x: f32) -> f64 {
        self.view_start + f64::from(x - rect.left()) / f64::from(self.zoom)
    }

    fn x_of(&self, rect: Rect, t: f64) -> f32 {
        rect.left() + ((t - self.view_start) * f64::from(self.zoom)) as f32
    }

    /// Shows the window. Called once per frame while the editor is open.
    pub fn show(&mut self, ctx: &egui::Context, node: NodeId, env: &Env) -> Outcome {
        let mut out = Outcome::default();
        if env.file != self.loaded_file {
            self.load(env);
        }
        out.notes.extend(self.tap_keys(ctx, env));
        let before = self.cues.clone();
        let mut open = true;
        let title = projekt_i18n::t!("subtitles.editor.title", name = env.name);
        let response = egui::Window::new(title)
            .id(Id::unique(("subtitles-editor", node.0)))
            .open(&mut open)
            .default_size([820.0, 560.0])
            .resizable(true)
            .show(ctx, |ui| self.content(ui, env, &mut out));
        self.rect = response.map(|r| r.response.rect);
        out.close = !open;

        // Undo step: one per gesture (a drag, the typing of a field), one per click or key.
        let active = ctx.input(|i| i.pointer.any_down()) || ctx.egui_wants_keyboard_input();
        if self.cues != before {
            if !(active && self.gesture_open) {
                self.push_undo(before);
            }
            self.redo.clear();
            self.gesture_open = active;
        } else if !active {
            self.gesture_open = false;
        }
        // The playhead moves: keep drawing.
        ctx.request_repaint();
        out
    }

    fn content(&mut self, ui: &mut egui::Ui, env: &Env, out: &mut Outcome) {
        if let Err(e) = &self.doc {
            if !e.is_empty() {
                ui.colored_label(theme::ERROR_TEXT, e);
            }
            if ui.button(projekt_i18n::t!("subtitles.editor.reload")).clicked() {
                self.load(env);
            }
            return;
        }
        self.toolbar(ui, env, out);
        ui.separator();
        self.controls(ui, env);
        ui.separator();
        self.tap_row(ui, env);
        ui.separator();
        self.timeline(ui, env);
        ui.add_space(4.0);
        self.list(ui, env);
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, env: &Env, out: &mut Outcome) {
        ui.horizontal(|ui| {
            let dirty = self.dirty();
            let save = egui::Button::new(format!("{} {}", egui_phosphor::regular::FLOPPY_DISK, projekt_i18n::t!("subtitles.editor.save")));
            if ui.add_enabled(dirty, save).on_hover_text(projekt_i18n::t!("subtitles.editor.save_tooltip")).clicked() {
                let note = self.save();
                if !note.is_empty() {
                    out.notes.push(note);
                }
            }
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE)).on_hover_text(projekt_i18n::t!("subtitles.editor.undo")).clicked() {
                self.undo();
            }
            if ui.add_enabled(!self.redo.is_empty(), egui::Button::new(egui_phosphor::regular::ARROW_CLOCKWISE)).on_hover_text(projekt_i18n::t!("subtitles.editor.redo")).clicked() {
                self.redo();
            }
            if ui.button(projekt_i18n::t!("subtitles.editor.reload")).on_hover_text(projekt_i18n::t!("subtitles.editor.reload_tooltip")).clicked() {
                self.load(env);
            }
            if dirty {
                ui.colored_label(theme::WARNING, projekt_i18n::t!("subtitles.editor.unsaved"));
            }
            if let Ok(doc) = &self.doc {
                let format = if doc.format == Format::Srt { "SRT" } else { "LRC" };
                ui.weak(format!("{format} - {}", doc.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
            }
        });
    }

    /// Playhead, edge buttons, global shift, zoom and grid.
    fn controls(&mut self, ui: &mut egui::Ui, env: &Env) {
        ui.horizontal_wrapped(|ui| {
            match env.playhead {
                Some(t) => {
                    let mut text = format!("{t:.3} s");
                    if let (true, Some(bpm)) = (env.transport, env.tempo) {
                        text = format!("{text} ({})", bars_text(beats_of(t, bpm, env.offset), env.beats_per_bar));
                    }
                    ui.label(egui::RichText::new(text).monospace());
                }
                None => {
                    ui.weak(projekt_i18n::t!("subtitles.editor.no_playhead"));
                }
            }
            let enabled = self.selected.is_some() && env.playhead.is_some();
            let (start, end) = (projekt_i18n::t!("subtitles.editor.start_here"), projekt_i18n::t!("subtitles.editor.end_here"));
            if let (Some(i), Some(t)) = (self.selected, env.playhead) {
                if ui.add_enabled(enabled, egui::Button::new(start)).on_hover_text(projekt_i18n::t!("subtitles.editor.start_here_tooltip")).clicked() {
                    subtitles::set_start(&mut self.cues, i, t);
                }
                if ui.add_enabled(enabled, egui::Button::new(end)).on_hover_text(projekt_i18n::t!("subtitles.editor.end_here_tooltip")).clicked() {
                    subtitles::set_end(&mut self.cues, i, t);
                }
            } else {
                ui.add_enabled(false, egui::Button::new(start));
                ui.add_enabled(false, egui::Button::new(end));
            }
            ui.separator();
            ui.label(projekt_i18n::t!("subtitles.editor.end_shift"));
            for (label, delta) in [("-100", -0.1), ("-10", -0.01), ("+10", 0.01), ("+100", 0.1)] {
                let b = egui::Button::new(format!("{label} ms"));
                if ui.add_enabled(self.selected.is_some(), b).clicked()
                    && let Some(i) = self.selected
                {
                    subtitles::nudge_end(&mut self.cues, i, delta);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(projekt_i18n::t!("subtitles.editor.shift_all"));
            ui.add(egui::DragValue::new(&mut self.shift).speed(0.01).fixed_decimals(3).suffix(" s"));
            if ui.button(projekt_i18n::t!("subtitles.editor.shift_apply")).on_hover_text(projekt_i18n::t!("subtitles.editor.shift_tooltip")).clicked() {
                subtitles::shift_all(&mut self.cues, self.shift);
            }
            ui.separator();
            ui.label(projekt_i18n::t!("subtitles.editor.zoom"));
            ui.add(egui::Slider::new(&mut self.zoom, ZOOM).logarithmic(true).show_value(false));
            if ui.button(projekt_i18n::t!("subtitles.editor.fit")).clicked() {
                self.fitted = false;
            }
            ui.checkbox(&mut self.follow, projekt_i18n::t!("subtitles.editor.follow"));
            ui.separator();
            let known = env.tempo.is_some();
            ui.add_enabled_ui(known, |ui| {
                ui.checkbox(&mut self.snap, projekt_i18n::t!("subtitles.editor.snap")).on_hover_text(projekt_i18n::t!("subtitles.editor.snap_tooltip"));
                egui::ComboBox::from_id_salt("subtitles-grid")
                    .width(80.0)
                    .selected_text(grid_label(self.grid))
                    .show_ui(ui, |ui| {
                        for g in [1.0, 0.5, 0.25] {
                            ui.selectable_value(&mut self.grid, g, grid_label(g));
                        }
                    });
            });
        });
    }

    fn tap_row(&mut self, ui: &mut egui::Ui, env: &Env) {
        ui.horizontal_wrapped(|ui| {
            let label = format!("{} {}", egui_phosphor::regular::HAND_TAP, projekt_i18n::t!("subtitles.editor.tap"));
            if ui.selectable_label(self.tap_armed, label).on_hover_text(projekt_i18n::t!("subtitles.editor.tap_tooltip")).clicked() {
                self.tap_armed = !self.tap_armed;
                if self.tap_armed {
                    self.tap = Tap::from(self.selected.unwrap_or(0));
                }
            }
            if self.tap_armed {
                ui.label(projekt_i18n::t!("subtitles.editor.tap_next", n = self.tap.next + 1, count = self.cues.len()));
                if ui.button(projekt_i18n::t!("subtitles.editor.tap_from_selection")).clicked() {
                    self.tap = Tap::from(self.selected.unwrap_or(0));
                }
                if ui.button(projekt_i18n::t!("subtitles.editor.tap_from_start")).clicked() {
                    self.tap = Tap::from(0);
                }
                ui.label(projekt_i18n::t!("subtitles.editor.latency"));
                ui.add(egui::DragValue::new(&mut self.latency_ms).speed(1.0).range(0.0..=500.0).suffix(" ms"));
                if env.playhead.is_none() {
                    ui.colored_label(theme::WARNING, projekt_i18n::t!("subtitles.editor.no_playhead"));
                }
                ui.weak(projekt_i18n::t!("subtitles.editor.tap_hint"));
            }
        });
    }

    fn timeline(&mut self, ui: &mut egui::Ui, env: &Env) {
        let width = ui.available_width().max(200.0);
        let height = RULER + 2.0 * LANE;
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click_and_drag());
        if !self.fitted {
            self.fit(rect.width());
        }
        if self.follow
            && self.drag.is_none()
            && let Some(p) = env.playhead
        {
            let span = f64::from(rect.width() / self.zoom);
            if p < self.view_start || p > self.view_start + span * 0.92 {
                self.view_start = (p - span * 0.08).max(0.0);
            }
        }
        // Zoom around the pointer with the wheel.
        if response.hovered() {
            let (scroll, pointer) = ui.input(|i| (i.smooth_scroll_delta.y, i.pointer.hover_pos()));
            if scroll != 0.0
                && let Some(p) = pointer
            {
                let anchor = self.time_at(rect, p.x);
                self.zoom = (self.zoom * (scroll * 0.004).exp()).clamp(*ZOOM.start(), *ZOOM.end());
                self.view_start = (anchor - f64::from(p.x - rect.left()) / f64::from(self.zoom)).max(0.0);
            }
        }

        let blocks: Vec<(usize, f32, f32)> = self
            .cues
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let l = self.x_of(rect, c.start);
                (i, l, self.x_of(rect, c.end).max(l + 3.0))
            })
            .collect();
        let step = self.step_beats();
        let snapped = |this: &Self, t: f64| if this.snap && env.tempo.is_some() { snap_time(t, env, step) } else { t };

        // Interaction.
        if response.drag_started()
            && let Some(origin) = ui.input(|i| i.pointer.press_origin())
        {
            self.drag = hit(&blocks, origin.x).map(|(index, grab)| Drag {
                index,
                grab,
                offset: self.time_at(rect, origin.x) - self.cues[index].start,
            });
            if let Some(d) = self.drag {
                self.selected = Some(d.index);
            }
        }
        if response.dragged() {
            match (self.drag, response.interact_pointer_pos()) {
                (Some(d), Some(p)) => {
                    let t = self.time_at(rect, p.x);
                    match d.grab {
                        Grab::Move => {
                            let start = snapped(self, t - d.offset);
                            subtitles::move_cue(&mut self.cues, d.index, start);
                        }
                        Grab::Start => {
                            let limit = self.cues[d.index].end - MIN_DURATION;
                            let start = snapped(self, t).min(limit);
                            self.cues[d.index].start = start.max(0.0);
                        }
                        Grab::End => {
                            let end = snapped(self, t);
                            subtitles::set_end(&mut self.cues, d.index, end);
                        }
                    }
                }
                (None, _) => {
                    // Background drag: pan.
                    let dx = response.drag_delta().x;
                    self.view_start = (self.view_start - f64::from(dx / self.zoom)).max(0.0);
                }
                _ => {}
            }
        }
        if response.drag_stopped() {
            if self.drag.take().is_some() {
                self.selected = subtitles::order_by_start(&mut self.cues, self.selected);
            }
        } else if response.clicked()
            && let Some(p) = response.interact_pointer_pos()
        {
            self.selected = hit(&blocks, p.x).map(|(i, _)| i);
        }
        // Cursor hint on the edges.
        if let Some(p) = response.hover_pos()
            && self.drag.is_none()
        {
            match hit(&blocks, p.x).map(|(_, g)| g) {
                Some(Grab::Start | Grab::End) => ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal),
                Some(Grab::Move) => ui.ctx().set_cursor_icon(egui::CursorIcon::Grab),
                None => {}
            }
        }

        // Drawing.
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 3.0, theme::BACKGROUND_HOLLOW);
        self.draw_ruler(&painter, rect, env);
        let playhead = env.playhead;
        for (i, l, r) in &blocks {
            let c = &self.cues[*i];
            let lane = (*i % 2) as f32;
            let top = rect.top() + RULER + lane * LANE + 3.0;
            let block = Rect::from_min_max(pos2(*l, top), pos2(*r, top + LANE - 6.0));
            if block.right() < rect.left() || block.left() > rect.right() {
                continue;
            }
            let current = playhead.is_some_and(|t| t >= c.start && t < c.end);
            let fill = if current { theme::ACCENT.gamma_multiply(0.85) } else { theme::ACCENT.gamma_multiply(0.45) };
            painter.rect_filled(block, 3.0, fill);
            let selected = self.selected == Some(*i);
            let stroke = if selected { Stroke::new(2.0, theme::WARNING) } else { Stroke::new(1.0, theme::BORDER_NODE) };
            painter.rect_stroke(block, 3.0, stroke, StrokeKind::Inside);
            let inner = block.shrink2(vec2(4.0, 0.0));
            let text = c.text.replace('\n', " / ");
            painter.with_clip_rect(inner.intersect(rect)).text(
                pos2(inner.left(), block.center().y),
                Align2::LEFT_CENTER,
                format!("{} {text}", i + 1),
                FontId::proportional(12.0),
                theme::TEXT_HEADER,
            );
        }
        if let Some(t) = playhead {
            let x = self.x_of(rect, t);
            if x >= rect.left() && x <= rect.right() {
                painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(1.5, theme::ERROR));
            }
        }
        painter.rect_stroke(rect, 3.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
        response.on_hover_text(projekt_i18n::t!("subtitles.editor.timeline_hint"));
    }

    /// Zooms to show every phrase.
    fn fit(&mut self, width: f32) {
        self.fitted = true;
        let (a, b) = self.cues.iter().fold((f64::INFINITY, 0.0f64), |(a, b), c| (a.min(c.start), b.max(c.end)));
        if a.is_finite() && b > a {
            self.view_start = (a - 0.5).max(0.0);
            self.zoom = (width / (b - self.view_start + 0.5) as f32).clamp(*ZOOM.start(), *ZOOM.end());
        }
    }

    fn draw_ruler(&self, painter: &egui::Painter, rect: Rect, env: &Env) {
        let font = FontId::monospace(10.0);
        let span = f64::from(rect.width() / self.zoom);
        let (t0, t1) = (self.view_start, self.view_start + span);
        painter.line_segment([pos2(rect.left(), rect.top() + RULER), pos2(rect.right(), rect.top() + RULER)], Stroke::new(1.0, theme::BORDER));
        // Beats grid when the tempo is known and the beats are not too close.
        if let Some(bpm) = env.tempo.filter(|b| *b > 0.0) {
            let beat_px = self.zoom * (60.0 / bpm) as f32;
            let per_bar = i64::from(env.beats_per_bar.max(1));
            let first = beats_of(t0, bpm, env.offset).floor() as i64;
            let last = beats_of(t1, bpm, env.offset).ceil() as i64;
            for b in first.max(0)..=last {
                let bar = b % per_bar == 0;
                if beat_px < 5.0 && !bar {
                    continue;
                }
                let x = self.x_of(rect, time_of(b as f64, bpm, env.offset));
                if x < rect.left() || x > rect.right() {
                    continue;
                }
                let color = if bar { theme::BORDER_NODE } else { theme::GRID };
                painter.line_segment([pos2(x, rect.top() + RULER), pos2(x, rect.bottom())], Stroke::new(1.0, color));
                if bar && beat_px * per_bar as f32 >= 36.0 {
                    painter.text(pos2(x + 2.0, rect.top() + 2.0), Align2::LEFT_TOP, (b / per_bar + 1).to_string(), font.clone(), theme::TEXT_SOFT);
                }
            }
            if env.transport {
                return;
            }
        }
        let step = [0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0, 300.0]
            .into_iter()
            .find(|s| (*s * f64::from(self.zoom)) >= 70.0)
            .unwrap_or(600.0);
        let mut t = (t0 / step).floor() * step;
        while t <= t1 {
            let x = self.x_of(rect, t);
            if x >= rect.left() && x <= rect.right() {
                painter.line_segment([pos2(x, rect.top() + RULER - 6.0), pos2(x, rect.top() + RULER)], Stroke::new(1.0, theme::TEXT_SOFT));
                let label = if step < 1.0 { format!("{t:.2}") } else { format!("{}:{:02}", (t / 60.0).floor() as i64, (t % 60.0).floor() as i64) };
                painter.text(pos2(x + 2.0, rect.top() + 2.0), Align2::LEFT_TOP, label, font.clone(), theme::TEXT_SOFT);
            }
            t += step;
        }
    }

    fn list(&mut self, ui: &mut egui::Ui, env: &Env) {
        if self.cues.is_empty() {
            ui.weak(projekt_i18n::t!("subtitles.editor.empty"));
            return;
        }
        ui.horizontal(|ui| {
            ui.weak(projekt_i18n::t!("subtitles.editor.col_text"));
            ui.add_space(ui.available_width() - 330.0);
            ui.weak(projekt_i18n::t!("subtitles.editor.col_start"));
            ui.add_space(52.0);
            ui.weak(projekt_i18n::t!("subtitles.editor.col_end"));
        });
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for i in 0..self.cues.len() {
                let current = env.playhead.is_some_and(|t| t >= self.cues[i].start && t < self.cues[i].end);
                let selected = self.selected == Some(i);
                let fill = if current { theme::ACCENT.gamma_multiply(0.30) } else { Color32::TRANSPARENT };
                let frame = egui::Frame::new().fill(fill).inner_margin(2.0).corner_radius(3.0);
                let shown = frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.selectable_label(selected, format!("{:>2}", i + 1)).clicked() {
                            self.selected = Some(i);
                        }
                        let width = (ui.available_width() - 340.0).max(80.0);
                        let mut text = self.cues[i].text.clone();
                        let r = ui.add(egui::TextEdit::multiline(&mut text).desired_rows(1).desired_width(width).margin(theme::FIELD_MARGIN));
                        if r.changed() && !text.trim().is_empty() {
                            self.cues[i].text = text;
                        }
                        if r.gained_focus() {
                            self.selected = Some(i);
                        }
                        let (mut start, mut end) = (self.cues[i].start, self.cues[i].end);
                        let bars = |t: f64| match (env.transport, env.tempo) {
                            (true, Some(bpm)) => bars_text(beats_of(t, bpm, env.offset), env.beats_per_bar),
                            _ => String::new(),
                        };
                        let r = ui.add(egui::DragValue::new(&mut start).speed(0.01).fixed_decimals(3).range(0.0..=f64::MAX).suffix(" s"));
                        if r.changed() {
                            subtitles::set_start(&mut self.cues, i, start);
                            self.selected = Some(i);
                        }
                        if !bars(start).is_empty() {
                            r.on_hover_text(bars(start));
                        }
                        let r = ui.add(egui::DragValue::new(&mut end).speed(0.01).fixed_decimals(3).range(0.0..=f64::MAX).suffix(" s"));
                        if r.changed() {
                            subtitles::set_end(&mut self.cues, i, end);
                            self.selected = Some(i);
                        }
                        if !bars(end).is_empty() {
                            r.on_hover_text(bars(end));
                        }
                        let c = &self.cues[i];
                        ui.weak(format!("{:.2} s", c.end - c.start));
                        if env.transport && env.tempo.is_some() {
                            ui.weak(bars(c.start));
                        }
                    });
                });
                if current && self.follow && env.playhead.is_some() {
                    shown.response.scroll_to_me(None);
                }
            }
        });
    }
}

fn grid_label(step: f64) -> String {
    if step >= 1.0 {
        projekt_i18n::t!("subtitles.editor.grid_beat")
    } else if step >= 0.5 {
        projekt_i18n::t!("subtitles.editor.grid_half")
    } else {
        projekt_i18n::t!("subtitles.editor.grid_quarter")
    }
}

/// The open editors, one per node.
#[derive(Default)]
pub struct Editors {
    open: BTreeMap<NodeId, SubtitlesEditor>,
}

impl Editors {
    /// Opens (or brings back) the editor of `node`.
    pub fn open(&mut self, node: NodeId, env: &Env) {
        self.open.entry(node).or_insert_with(|| SubtitlesEditor::new(env));
    }

    pub fn is_open(&self, node: NodeId) -> bool {
        self.open.contains_key(&node)
    }

    pub fn ids(&self) -> Vec<NodeId> {
        self.open.keys().copied().collect()
    }

    pub fn close(&mut self, node: NodeId) {
        self.open.remove(&node);
    }

    pub fn clear(&mut self) {
        self.open.clear();
    }

    /// True if an editor has unsaved edits.
    pub fn dirty(&self) -> bool {
        self.open.values().any(SubtitlesEditor::dirty)
    }

    /// Shows the editor of `node`; it closes itself when its window is closed.
    pub fn show(&mut self, ctx: &egui::Context, node: NodeId, env: &Env) -> Vec<String> {
        let Some(editor) = self.open.get_mut(&node) else { return vec![] };
        let out = editor.show(ctx, node, env);
        if out.close {
            self.open.remove(&node);
        }
        out.notes
    }

    /// Takes Ctrl+Z and Ctrl+Shift+Z for the editor under the pointer, before the application's
    /// own shortcuts (which would undo the graph). True if a key was taken.
    pub fn handle_undo_keys(&mut self, ctx: &egui::Context) -> bool {
        self.open.values_mut().any(|e| e.handle_undo_keys(ctx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> Env {
        Env { tempo: Some(120.0), beats_per_bar: 4, offset: 1.0, transport: true, ..Env::default() }
    }

    #[test]
    fn beats_and_time_are_inverse_with_the_offset() {
        let e = env();
        // 120 BPM: one beat is 0.5 s; the offset of 1 s moves the file time.
        assert!((beats_of(3.0, 120.0, e.offset) - 4.0).abs() < 1e-9);
        assert!((time_of(4.0, 120.0, e.offset) - 3.0).abs() < 1e-9);
    }

    #[test]
    fn bars_are_counted_from_one_with_hundredths_of_a_beat() {
        assert_eq!(bars_text(0.0, 4), "1.1.00");
        assert_eq!(bars_text(5.25, 4), "2.2.25");
        assert_eq!(bars_text(7.999, 4), "2.4.99");
        assert_eq!(bars_text(9.0, 3), "4.1.00");
    }

    #[test]
    fn snapping_follows_the_beat_grid_or_does_nothing_without_tempo() {
        let e = env();
        // Beat 4.3 -> 4.0 on whole beats, 4.5 on half beats.
        let t = time_of(4.3, 120.0, e.offset);
        assert!((snap_time(t, &e, 1.0) - time_of(4.0, 120.0, e.offset)).abs() < 1e-9);
        assert!((snap_time(t, &e, 0.5) - time_of(4.5, 120.0, e.offset)).abs() < 1e-9);
        assert_eq!(snap_time(1.234, &Env::default(), 1.0), 1.234);
    }

    #[test]
    fn hit_distinguishes_edges_and_body_and_prefers_the_topmost() {
        let blocks = [(0, 10.0, 110.0), (1, 100.0, 200.0)];
        assert_eq!(hit(&blocks, 50.0), Some((0, Grab::Move)));
        assert_eq!(hit(&blocks, 11.0), Some((0, Grab::Start)));
        assert_eq!(hit(&blocks, 199.0), Some((1, Grab::End)));
        // Overlap: the later block is on top.
        assert_eq!(hit(&blocks, 105.0).map(|h| h.0), Some(1));
        assert_eq!(hit(&blocks, 300.0), None);
    }

    #[test]
    fn editing_history_goes_back_and_forth() {
        let mut e = SubtitlesEditor::new(&Env::default());
        e.cues = vec![Cue { start: 1.0, end: 2.0, text: "a".into() }];
        e.push_undo(e.cues.clone());
        subtitles::move_cue(&mut e.cues, 0, 3.0);
        e.undo();
        assert_eq!(e.cues[0].start, 1.0);
        e.redo();
        assert_eq!(e.cues[0].start, 3.0);
        assert!(e.dirty());
    }
}
