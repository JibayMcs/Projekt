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

use egui::{Align2, FontId, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use projekt_engine::subtitles::{self, Cue, Document, Format, MIN_DURATION, Tap};
use projekt_graph::NodeId;

use crate::theme;

/// Height of the time ruler, and of one lane of the timeline (points).
const RULER: f32 = theme::CONTROL_HEIGHT;
const LANE: f32 = theme::CONTROL_HEIGHT + theme::SPACE_M;
/// Width of the edge of a block that stretches it instead of moving it (points).
const EDGE: f32 = theme::SPACE_S;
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

/// Undo and redo steps of one editor. `base` is the list of phrases as of the end of the last
/// frame: whatever changed since then (a mark, a button, a drag...) is one step. Each step keeps
/// the tap mode as it was too (next phrase, open phrase), so undoing a mark taps that phrase again.
#[derive(Default)]
struct History {
    past: Vec<(Vec<Cue>, Tap)>,
    future: Vec<(Vec<Cue>, Tap)>,
    base: Vec<Cue>,
    /// The tap mode as of the end of the last frame, saved with `base`.
    base_tap: Tap,
    /// The change of the last frame already made its step: a gesture still going on adds none.
    gesture_open: bool,
}

impl History {
    /// A history whose baseline is `cues`, with no step yet.
    #[cfg(test)]
    fn starting_from(cues: &[Cue]) -> History {
        History { base: cues.to_vec(), ..History::default() }
    }

    fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    fn push_past(&mut self, step: (Vec<Cue>, Tap)) {
        self.past.push(step);
        if self.past.len() > UNDO_DEPTH {
            self.past.remove(0);
        }
    }

    /// Records what changed since the last frame. `active`: a pointer button or a key is held, so
    /// the change may still belong to the gesture that already made its step. A change of the tap
    /// mode alone (the "from selection" entry) is not a step, but the next step keeps it.
    fn record(&mut self, cues: &[Cue], tap: &Tap, active: bool) {
        if cues != self.base.as_slice() {
            if !(active && self.gesture_open) {
                self.push_past((self.base.clone(), self.base_tap.clone()));
            }
            self.future.clear();
            self.gesture_open = active;
            self.base = cues.to_vec();
        } else if !active {
            self.gesture_open = false;
        }
        self.base_tap = tap.clone();
    }

    /// Replaces the phrases (a reload) as one step, when `undoable` and they change. The tap mode
    /// starts again from the first phrase.
    fn replace(&mut self, cues: &mut Vec<Cue>, tap: &mut Tap, next: Vec<Cue>, undoable: bool) {
        if undoable && *cues != next {
            self.push_past((cues.clone(), tap.clone()));
            self.future.clear();
        }
        *cues = next.clone();
        *tap = Tap::default();
        self.base = next;
        self.base_tap = Tap::default();
        self.gesture_open = false;
    }

    /// Steps back: `cues` and `tap` take their previous state. The step is not a change to record.
    fn undo(&mut self, cues: &mut Vec<Cue>, tap: &mut Tap) -> bool {
        let Some((previous, previous_tap)) = self.past.pop() else { return false };
        self.future.push((std::mem::replace(cues, previous), std::mem::replace(tap, previous_tap)));
        self.base = cues.clone();
        self.base_tap = tap.clone();
        self.gesture_open = false;
        true
    }

    /// Steps forward: the inverse of [`History::undo`].
    fn redo(&mut self, cues: &mut Vec<Cue>, tap: &mut Tap) -> bool {
        let Some((next, next_tap)) = self.future.pop() else { return false };
        let current = (std::mem::replace(cues, next), std::mem::replace(tap, next_tap));
        self.push_past(current);
        self.base = cues.clone();
        self.base_tap = tap.clone();
        self.gesture_open = false;
        true
    }
}

/// A key of the tap mode, as pressed (`true`) or released.
type TapKeyEvent = (Key, bool, bool);

/// What the tap mode did with one frame of keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TapResult {
    /// Phrase started by a key, to select in the list.
    selected: Option<usize>,
    /// A key asked for a phrase but every phrase is already tapped.
    all_tapped: bool,
}

/// Applies the tap-mode keys of one frame. `keys` are (key, pressed, repeat). `t` is the file time
/// of the playhead less the latency; without a playhead (`None`) no mark is placed and a held T is
/// only forgotten. `now` is the frame time (seconds). While the mode is off, marks are ignored and
/// a held T is forgotten, so its later release cannot end a phrase.
fn tap_frame(
    armed: bool,
    tap: &mut Tap,
    cues: &mut [Cue],
    pressed_at: &mut Option<f64>,
    keys: &[TapKeyEvent],
    t: Option<f64>,
    now: f64,
) -> TapResult {
    let mut result = TapResult::default();
    if !armed {
        *pressed_at = None;
        return result;
    }
    for &(key, pressed, repeat) in keys {
        match (key, pressed, repeat) {
            (Key::T, true, false) => {
                let Some(t) = t else { continue };
                if tap.start(cues, t) {
                    result.selected = Some(tap.next - 1);
                    *pressed_at = Some(now);
                } else {
                    result.all_tapped = true;
                }
            }
            (Key::T, false, _) => {
                // A long press is "start, then end on release"; a short one leaves the phrase open.
                let held_long = pressed_at.take().is_some_and(|at| now - at >= HOLD_SECONDS);
                if let (true, Some(t)) = (held_long, t) {
                    tap.end(cues, t);
                }
            }
            (Key::Y, true, false) => {
                if let Some(t) = t {
                    tap.end(cues, t);
                }
            }
            _ => {}
        }
    }
    result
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
    history: History,
    /// The file changed on disk since it was read: saving needs an explicit overwrite.
    conflict: bool,
    /// The `file` parameter names another file while edits are unsaved: the new file is read
    /// once they are saved (in the file being edited) or dropped by « Recharger ».
    file_switch_pending: bool,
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
    /// The window was closed with unsaved edits: « Enregistrer / Abandonner / Annuler » is asked.
    confirm_close: bool,
}

impl SubtitlesEditor {
    pub fn new(env: &Env) -> Self {
        let mut e = SubtitlesEditor {
            doc: Err(String::new()),
            loaded_file: String::new(),
            cues: vec![],
            saved: vec![],
            history: History::default(),
            conflict: false,
            file_switch_pending: false,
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
            confirm_close: false,
        };
        e.load(env);
        e
    }

    /// Reads the file again: the edits in memory are replaced (undoable).
    fn load(&mut self, env: &Env) {
        self.loaded_file = env.file.clone();
        self.conflict = false;
        self.file_switch_pending = false;
        match Document::load(&env.file, env.folder.as_deref(), env.max_duration) {
            Ok(doc) => {
                // A reload is one undo step (none for the first load, when there is nothing to undo).
                let undoable = !self.cues.is_empty();
                self.history.replace(&mut self.cues, &mut self.tap, doc.cues.clone(), undoable);
                self.saved = doc.cues.clone();
                self.doc = Ok(doc);
                self.selected = self.selected.filter(|i| *i < self.cues.len());
                self.tap_pressed_at = None;
                self.fitted = false;
            }
            Err(e) => self.doc = Err(e),
        }
    }

    fn dirty(&self) -> bool {
        self.cues != self.saved
    }

    /// Follows the file on disk: edited elsewhere (an MCP tool, a text editor) and nothing unsaved
    /// here, it is read again (one undo step); with unsaved edits, the conflict is shown and
    /// nothing is overwritten.
    fn sync_with_disk(&mut self, env: &Env) {
        let Ok(doc) = &self.doc else { return };
        if !doc.changed_on_disk() || !doc.path.exists() {
            return;
        }
        if self.dirty() {
            self.conflict = true;
        } else {
            self.load(env);
        }
    }

    /// Follows the `file` parameter: another file is read at once, unless edits are unsaved here,
    /// in which case, as in [`SubtitlesEditor::sync_with_disk`], the case is shown and nothing is
    /// replaced (saving writes the file being edited, then the new one is read).
    fn follow_file_param(&mut self, env: &Env) {
        if env.file == self.loaded_file {
            self.file_switch_pending = false;
        } else if self.doc.is_ok() && self.dirty() {
            self.file_switch_pending = true;
        } else {
            self.load(env);
        }
    }

    /// The tap keys are for the active editor, and only while the document is readable (otherwise
    /// the marks could not be saved nor seen).
    fn taps_enabled(&self, active: bool) -> bool {
        active && self.doc.is_ok()
    }

    /// Steps back (button or Ctrl+Z).
    pub fn undo(&mut self) {
        if self.history.undo(&mut self.cues, &mut self.tap) {
            self.selected = self.selected.filter(|i| *i < self.cues.len());
            // A T held across the step must not end the phrase the step reopened.
            self.tap_pressed_at = None;
        }
    }

    /// Steps forward (button or Ctrl+Shift+Z).
    pub fn redo(&mut self) {
        if self.history.redo(&mut self.cues, &mut self.tap) {
            self.selected = self.selected.filter(|i| *i < self.cues.len());
            self.tap_pressed_at = None;
        }
    }

    /// Writes the file (sorted by start), keeping its format; the node reloads it. `force`: write
    /// even if the file changed on disk, which keeps its version in a copy. Returns the message.
    fn save(&mut self, force: bool) -> String {
        // The selection follows its phrase through the sort, so a failed write keeps it.
        self.selected = subtitles::order_by_start(&mut self.cues, self.selected);
        // The sort is no edit: the next frame records no undo step for it.
        self.history.base = self.cues.clone();
        let Ok(doc) = &mut self.doc else { return String::new() };
        doc.cues = self.cues.clone();
        let result = if force { doc.save_over_disk() } else { doc.save().map(|()| None) };
        match result {
            Ok(copy) => {
                self.selected = None;
                self.saved = self.cues.clone();
                self.conflict = false;
                let mut note = projekt_i18n::t!("subtitles.editor.saved", path = doc.path.display(), backup = doc.backup_path().display());
                if let Some(copy) = copy {
                    note = format!("{note} {}", projekt_i18n::t!("subtitles.editor.external_kept", path = copy.display()));
                }
                for warning in doc.warnings() {
                    note = format!("{note} {warning}.");
                }
                note
            }
            Err(e) => {
                self.conflict = doc.changed_on_disk();
                e
            }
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
    fn tap_keys(&mut self, ctx: &egui::Context, env: &Env, active: bool) -> Vec<String> {
        // While a field is typed in, no key is a mark, and its release does not reach tap_frame:
        // a T held when typing starts is forgotten, so a later release ends nothing.
        let typing = ctx.egui_wants_keyboard_input();
        if typing {
            self.tap_pressed_at = None;
        }
        let keys: Vec<TapKeyEvent> = if typing || !self.taps_enabled(active) {
            vec![]
        } else {
            ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Key { key, pressed, repeat, modifiers, .. } if !modifiers.command && !modifiers.alt => {
                            Some((*key, *pressed, *repeat))
                        }
                        _ => None,
                    })
                    .collect()
            })
        };
        let t = env.playhead.map(|p| (p - self.latency_ms / 1000.0).max(0.0));
        let now = ctx.input(|i| i.time);
        let result = tap_frame(self.tap_armed, &mut self.tap, &mut self.cues, &mut self.tap_pressed_at, &keys, t, now);
        if let Some(i) = result.selected {
            self.selected = Some(i);
        }
        if result.all_tapped { vec![projekt_i18n::t!("subtitles.editor.tap_done")] } else { vec![] }
    }

    fn time_at(&self, rect: Rect, x: f32) -> f64 {
        self.view_start + f64::from(x - rect.left()) / f64::from(self.zoom)
    }

    fn x_of(&self, rect: Rect, t: f64) -> f32 {
        rect.left() + ((t - self.view_start) * f64::from(self.zoom)) as f32
    }

    /// Shows the window. Called once per frame while the editor is open.
    pub fn show(&mut self, ctx: &egui::Context, node: NodeId, env: &Env, active: bool) -> Outcome {
        let mut out = Outcome::default();
        self.follow_file_param(env);
        self.sync_with_disk(env);
        out.notes.extend(self.tap_keys(ctx, env, active));
        // The node keeps its default name: the title says it once.
        let plain = projekt_i18n::t!("subtitles.editor.title_plain");
        let title = if env.name.trim() == plain { plain } else { projekt_i18n::t!("subtitles.editor.title", name = env.name) };
        let height = theme::work_area(ctx).height();
        let shown = theme::Floating::new(("subtitles-editor", node.0), title)
            .width(theme::WINDOW_WIDTH_WIDE)
            .resizable(height)
            .show(ctx, |ui| self.content(ui, env, &mut out));
        self.rect = shown.rect;
        if shown.closed {
            // Unsaved edits are not dropped without asking.
            if self.doc.is_ok() && self.dirty() {
                self.confirm_close = true;
            } else {
                out.close = true;
            }
        }
        if self.confirm_close {
            self.close_dialog(ctx, node, &mut out);
        }

        // Undo steps: every change of the frame (marks, buttons, drags, typing), one per gesture.
        let active = ctx.input(|i| i.pointer.any_down()) || ctx.egui_wants_keyboard_input();
        self.history.record(&self.cues, &self.tap, active);
        // The playhead moves: keep drawing.
        ctx.request_repaint();
        out
    }

    /// The unsaved-changes prompt, asked when the window is closed with unsaved edits:
    /// save then close, close without saving, or keep the editor open.
    fn close_dialog(&mut self, ctx: &egui::Context, node: NodeId, out: &mut Outcome) {
        let mut choice = None;
        let shown = theme::Floating::dialog(("subtitles-editor-close", node.0), projekt_i18n::t!("subtitles.editor.close_title")).show(ctx, |ui| {
            ui.add(egui::Label::new(projekt_i18n::t!("subtitles.editor.close_question")).wrap());
            theme::window_actions(ui, |ui| {
                if theme::button_primary(ui, true, &projekt_i18n::t!("subtitles.editor.close_save")).clicked() {
                    choice = Some(CloseChoice::Save);
                }
                if ui.button(projekt_i18n::t!("subtitles.editor.close_discard")).clicked() {
                    choice = Some(CloseChoice::Discard);
                }
                if ui.button(projekt_i18n::t!("subtitles.editor.close_cancel")).clicked() {
                    choice = Some(CloseChoice::Cancel);
                }
            });
        });
        if shown.closed && choice.is_none() {
            choice = Some(CloseChoice::Cancel);
        }
        if let Some(choice) = choice {
            self.answer_close(choice, out);
        }
    }

    /// Applies the answer to the close question. A failed save keeps the editor open (the error
    /// is shown, the edits stay).
    fn answer_close(&mut self, choice: CloseChoice, out: &mut Outcome) {
        self.confirm_close = false;
        match choice {
            CloseChoice::Save => {
                let note = self.save(false);
                if !note.is_empty() {
                    out.notes.push(note);
                }
                out.close = !self.dirty();
            }
            CloseChoice::Discard => out.close = true,
            CloseChoice::Cancel => {}
        }
    }

    /// The node is gone while edits are unsaved: they are written to a copy next to the file
    /// (`paroles.secours-<ms>.srt`), never over it. Returns the message for the user, if any.
    fn rescue(&self) -> Option<String> {
        let Ok(doc) = &self.doc else { return None };
        if !self.dirty() {
            return None;
        }
        let path = rescue_path(&doc.path);
        let text = subtitles::write(&doc.original, &self.cues, doc.format);
        Some(match std::fs::write(&path, text) {
            Ok(()) => projekt_i18n::t!("subtitles.editor.rescued", path = path.display()),
            Err(e) => projekt_i18n::t!("subtitles.editor.rescue_failed", path = path.display(), e = e),
        })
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
        self.controls(ui, env, out);
        ui.add_space(theme::SPACE_XS);
        self.timeline(ui, env);
        ui.add_space(theme::SPACE_S);
        self.list(ui, env);
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, env: &Env, out: &mut Outcome) {
        ui.horizontal(|ui| {
            let dirty = self.dirty();
            let save = egui::Button::new(format!("{} {}", egui_phosphor::regular::FLOPPY_DISK, projekt_i18n::t!("subtitles.editor.save")));
            if ui.add_enabled(dirty, save).on_hover_text(projekt_i18n::t!("subtitles.editor.save_tooltip")).clicked() {
                let note = self.save(false);
                if !note.is_empty() {
                    out.notes.push(note);
                }
            }
            if ui.add_enabled(self.history.can_undo(), egui::Button::new(egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE)).on_hover_text(projekt_i18n::t!("subtitles.editor.undo")).clicked() {
                self.undo();
            }
            if ui.add_enabled(self.history.can_redo(), egui::Button::new(egui_phosphor::regular::ARROW_CLOCKWISE)).on_hover_text(projekt_i18n::t!("subtitles.editor.redo")).clicked() {
                self.redo();
            }
            if ui.button(projekt_i18n::t!("subtitles.editor.reload")).on_hover_text(projekt_i18n::t!("subtitles.editor.reload_tooltip")).clicked() {
                self.load(env);
            }
            if self.conflict {
                ui.colored_label(theme::ERROR_TEXT, projekt_i18n::t!("subtitles.editor.conflict"));
                let overwrite = ui.button(projekt_i18n::t!("subtitles.editor.overwrite")).on_hover_text(projekt_i18n::t!("subtitles.editor.overwrite_tooltip"));
                if overwrite.clicked() {
                    let note = self.save(true);
                    if !note.is_empty() {
                        out.notes.push(note);
                    }
                }
            }
            if self.dirty() {
                ui.colored_label(theme::WARNING, projekt_i18n::t!("subtitles.editor.unsaved"));
            }
            if self.file_switch_pending {
                ui.colored_label(theme::ERROR_TEXT, projekt_i18n::t!("subtitles.editor.file_switch", file = env.file));
            }
            if let Ok(doc) = &self.doc {
                let format = if doc.format == Format::Srt { "SRT" } else { "LRC" };
                ui.weak(format!("{format} - {}", doc.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
            }
        });
        // What saving would not keep (blocks skipped at reading, empty phrases...), shown before.
        if let Ok(doc) = &self.doc {
            for warning in doc.warnings_for(&self.cues) {
                ui.colored_label(theme::WARNING, format!("{} {warning}", egui_phosphor::regular::WARNING));
            }
        }
    }

    /// Three rows: the selected phrase (playhead, edges), the whole file (global shift, tap mode),
    /// the view of the timeline (zoom, follow, grid).
    fn controls(&mut self, ui: &mut egui::Ui, env: &Env, out: &mut Outcome) {
        ui.spacing_mut().interact_size.x = theme::FIELD_NUMBER_WIDTH;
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
            let why = if env.playhead.is_none() { projekt_i18n::t!("subtitles.editor.no_playhead") } else { projekt_i18n::t!("subtitles.editor.select_first") };
            let start = ui
                .add_enabled(enabled, egui::Button::new(projekt_i18n::t!("subtitles.editor.start_here")))
                .on_hover_text(projekt_i18n::t!("subtitles.editor.start_here_tooltip"))
                .on_disabled_hover_text(&why);
            let end = ui
                .add_enabled(enabled, egui::Button::new(projekt_i18n::t!("subtitles.editor.end_here")))
                .on_hover_text(projekt_i18n::t!("subtitles.editor.end_here_tooltip"))
                .on_disabled_hover_text(&why);
            if let (Some(i), Some(t)) = (self.selected, env.playhead) {
                if start.clicked() {
                    subtitles::set_start(&mut self.cues, i, t);
                }
                if end.clicked() {
                    subtitles::set_end(&mut self.cues, i, t);
                }
            }
            ui.separator();
            ui.label(projekt_i18n::t!("subtitles.editor.end_shift"));
            for (label, delta) in [("-100", -0.1), ("-10", -0.01), ("+10", 0.01), ("+100", 0.1)] {
                let b = egui::Button::new(format!("{label} ms"));
                if ui.add_enabled(self.selected.is_some(), b).on_disabled_hover_text(projekt_i18n::t!("subtitles.editor.select_first")).clicked()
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
                let applied = subtitles::shift_all(&mut self.cues, self.shift);
                if (applied - self.shift).abs() > 1e-9 {
                    out.notes.push(projekt_i18n::t!("subtitles.editor.shift_clamped", applied = format!("{applied:.3}")));
                }
            }
            ui.separator();
            self.tap_row(ui, env);
        });
        ui.horizontal_wrapped(|ui| {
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
                    .width(theme::FIELD_CHOICE_WIDTH)
                    .selected_text(grid_label(self.grid))
                    .show_ui(ui, |ui| {
                        for g in [1.0, 0.5, 0.25] {
                            ui.selectable_value(&mut self.grid, g, grid_label(g));
                        }
                    });
            })
            .response
            .on_disabled_hover_text(projekt_i18n::t!("subtitles.editor.snap_tooltip"));
        });
    }

    /// Tap mode: its switch and, when armed, where it stands and its settings (in the row of the
    /// caller).
    fn tap_row(&mut self, ui: &mut egui::Ui, env: &Env) {
        let label = format!("{} {}", egui_phosphor::regular::HAND_TAP, projekt_i18n::t!("subtitles.editor.tap"));
        if ui.selectable_label(self.tap_armed, label).on_hover_text(projekt_i18n::t!("subtitles.editor.tap_tooltip")).clicked() {
            self.tap_armed = !self.tap_armed;
            if self.tap_armed {
                self.tap = Tap::from(self.selected.unwrap_or(0));
            }
        }
        if self.tap_armed {
            if self.tap.next < self.cues.len() {
                ui.label(projekt_i18n::t!("subtitles.editor.tap_next", n = self.tap.next + 1, count = self.cues.len()));
            } else {
                ui.label(projekt_i18n::t!("subtitles.editor.tap_done"));
            }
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
        painter.rect_filled(rect, theme::RADIUS_SMALL, theme::BACKGROUND_HOLLOW);
        self.draw_ruler(&painter, rect, env);
        let playhead = env.playhead;
        for (i, l, r) in &blocks {
            let c = &self.cues[*i];
            let lane = (*i % 2) as f32;
            let top = rect.top() + RULER + lane * LANE + theme::SPACE_XS;
            let block = Rect::from_min_max(pos2(*l, top), pos2(*r, top + LANE - 2.0 * theme::SPACE_XS));
            if block.right() < rect.left() || block.left() > rect.right() {
                continue;
            }
            let current = playhead.is_some_and(|t| t >= c.start && t < c.end);
            let fill = if current { theme::ACCENT.gamma_multiply(0.85) } else { theme::ACCENT.gamma_multiply(0.45) };
            painter.rect_filled(block, theme::RADIUS_SMALL, fill);
            let selected = self.selected == Some(*i);
            let stroke = if selected { Stroke::new(theme::STROKE_STRONG, theme::WARNING) } else { Stroke::new(theme::STROKE, theme::BORDER_NODE) };
            painter.rect_stroke(block, theme::RADIUS_SMALL, stroke, StrokeKind::Inside);
            let inner = block.shrink2(vec2(theme::SPACE_XS, 0.0));
            let text = c.text.replace('\n', " / ");
            painter.with_clip_rect(inner.intersect(rect)).text(
                pos2(inner.left(), block.center().y),
                Align2::LEFT_CENTER,
                format!("{} {text}", i + 1),
                FontId::proportional(theme::TEXT_SMALL),
                theme::TEXT_HEADER,
            );
        }
        if let Some(t) = playhead {
            let x = self.x_of(rect, t);
            if x >= rect.left() && x <= rect.right() {
                painter.line_segment([pos2(x, rect.top()), pos2(x, rect.bottom())], Stroke::new(theme::STROKE_ACCENT, theme::ERROR));
            }
        }
        painter.rect_stroke(rect, theme::RADIUS_SMALL, Stroke::new(theme::STROKE, theme::BORDER), StrokeKind::Inside);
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
        let font = FontId::monospace(theme::TEXT_MONO);
        // A label is drawn only when it fits whole before the right edge (never cut).
        let label_at = |x: f32, text: String| {
            let galley = painter.layout_no_wrap(text, font.clone(), theme::TEXT_SOFT);
            if x + theme::SPACE_2XS + galley.size().x <= rect.right() {
                painter.galley(pos2(x + theme::SPACE_2XS, rect.top() + theme::SPACE_2XS), galley, theme::TEXT_SOFT);
            }
        };
        let span = f64::from(rect.width() / self.zoom);
        let (t0, t1) = (self.view_start, self.view_start + span);
        painter.line_segment([pos2(rect.left(), rect.top() + RULER), pos2(rect.right(), rect.top() + RULER)], Stroke::new(theme::STROKE, theme::BORDER));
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
                painter.line_segment([pos2(x, rect.top() + RULER), pos2(x, rect.bottom())], Stroke::new(theme::STROKE, color));
                if bar && beat_px * per_bar as f32 >= 36.0 {
                    label_at(x, (b / per_bar + 1).to_string());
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
                painter.line_segment([pos2(x, rect.top() + RULER - theme::SPACE_S), pos2(x, rect.top() + RULER)], Stroke::new(theme::STROKE, theme::TEXT_SOFT));
                let label = if step < 1.0 { format!("{t:.2}") } else { format!("{}:{:02}", (t / 60.0).floor() as i64, (t % 60.0).floor() as i64) };
                label_at(x, label);
            }
            t += step;
        }
    }

    /// The phrases, one row each: number, text, start, end, duration (and the bar when the
    /// Ableton transport gives the time), under titled columns.
    fn list(&mut self, ui: &mut egui::Ui, env: &Env) {
        if self.cues.is_empty() {
            theme::window_note(ui, &projekt_i18n::t!("subtitles.editor.empty"));
            return;
        }
        let bars_shown = env.transport && env.tempo.is_some();
        let current_row = env.playhead.and_then(|t| self.cues.iter().position(|c| t >= c.start && t < c.end));
        let number = theme::SPACE_2XL;
        let field = theme::FIELD_NUMBER_WIDTH;
        let columns = if bars_shown { 4.0 } else { 3.0 };
        let gap = ui.spacing().item_spacing.x;
        // The text takes what the number and the time columns leave (and the scroll bar's room).
        let text_width = |ui: &egui::Ui| (ui.available_width() - number - columns * (field + gap) - gap - theme::SCROLL_GUTTER).max(field);
        let head = |ui: &mut egui::Ui, key: &str, width: f32| {
            cell(ui, width, |ui| ui.label(egui::RichText::new(projekt_i18n::translate(key, &[])).size(theme::TEXT_SMALL).color(theme::TEXT_SOFT)));
        };
        let width = text_width(ui);
        ui.horizontal(|ui| {
            cell(ui, number, |_| ());
            head(ui, "subtitles.editor.col_text", width);
            head(ui, "subtitles.editor.col_start", field);
            head(ui, "subtitles.editor.col_end", field);
            head(ui, "subtitles.editor.col_duration", field);
        });
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().interact_size.x = field;
            for i in 0..self.cues.len() {
                // The phrase being played: accent background behind its row.
                let background = ui.painter().add(egui::Shape::Noop);
                let row = ui.horizontal(|ui| {
                    let selected = self.selected == Some(i);
                    cell(ui, number, |ui| {
                        if ui.selectable_label(selected, format!("{}", i + 1)).clicked() {
                            self.selected = Some(i);
                        }
                    });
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
                    let duration = format!("{:.2} s", c.end - c.start);
                    cell(ui, field, |ui| ui.weak(duration));
                    if bars_shown {
                        let at = bars(c.start);
                        cell(ui, field, |ui| ui.weak(at));
                    }
                });
                if current_row == Some(i) {
                    let rect = row.response.rect.expand(theme::SPACE_2XS);
                    ui.painter().set(background, egui::Shape::rect_filled(rect, theme::RADIUS_SMALL, theme::ACCENT.gamma_multiply(0.3)));
                    if self.follow && env.playhead.is_some() {
                        row.response.scroll_to_me(None);
                    }
                }
            }
        });
    }
}

/// A cell of `width` points of a list row, its content vertically centred.
fn cell<R>(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(vec2(width, theme::CONTROL_HEIGHT), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(width);
        add(ui)
    })
    .inner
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

/// Answer to the unsaved-changes prompt when an editor is closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CloseChoice {
    Save,
    Discard,
    Cancel,
}

/// A free path for the rescue copy of `file`: `paroles.secours-<ms>.srt` (same extension, so the
/// copy opens as subtitles too).
fn rescue_path(file: &std::path::Path) -> PathBuf {
    let millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let stem = file.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = file.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut path = file.with_file_name(format!("{stem}.secours-{millis}{ext}"));
    let mut n = 1;
    while path.exists() {
        path = file.with_file_name(format!("{stem}.secours-{millis}-{n}{ext}"));
        n += 1;
    }
    path
}

/// The open editors, one per node.
#[derive(Default)]
pub struct Editors {
    open: BTreeMap<NodeId, SubtitlesEditor>,
    /// The editor the tap keys go to: the last one opened or clicked.
    active: Option<NodeId>,
}

impl Editors {
    /// Opens (or brings back) the editor of `node`.
    pub fn open(&mut self, node: NodeId, env: &Env) {
        self.open.entry(node).or_insert_with(|| SubtitlesEditor::new(env));
        self.active = Some(node);
    }

    pub fn ids(&self) -> Vec<NodeId> {
        self.open.keys().copied().collect()
    }

    pub fn close(&mut self, node: NodeId) {
        self.open.remove(&node);
        if self.active == Some(node) {
            self.active = self.open.keys().next().copied();
        }
    }

    /// Closes the editor of a node that is gone. Unsaved edits are kept in a rescue copy next to
    /// the file; returns the warning for the user, if any.
    pub fn close_lost(&mut self, node: NodeId) -> Option<String> {
        let note = self.open.get(&node).and_then(SubtitlesEditor::rescue);
        self.close(node);
        note
    }

    /// Shows the editor of `node`; it closes itself when its window is closed.
    pub fn show(&mut self, ctx: &egui::Context, node: NodeId, env: &Env) -> Vec<String> {
        let Some(editor) = self.open.get_mut(&node) else { return vec![] };
        let out = editor.show(ctx, node, env, self.active == Some(node));
        let clicked_inside = editor.rect.zip(ctx.input(|i| i.pointer.interact_pos())).is_some_and(|(r, p)| r.contains(p))
            && ctx.input(|i| i.pointer.any_pressed());
        if clicked_inside {
            self.active = Some(node);
        }
        if out.close {
            self.close(node);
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

    fn lyrics() -> Vec<Cue> {
        vec![
            Cue { start: 1.0, end: 2.5, text: "un".into() },
            Cue { start: 3.0, end: 4.0, text: "deux".into() },
            Cue { start: 4.0, end: 7.0, text: "trois".into() },
        ]
    }

    /// An editor holding `cues` (no file), with its history starting from them.
    fn editor_with(cues: Vec<Cue>) -> SubtitlesEditor {
        let mut e = SubtitlesEditor::new(&Env::default());
        e.history = History::starting_from(&cues);
        e.cues = cues;
        e
    }

    /// As in a frame: the change made by the code above, then the end of the frame.
    fn frame(e: &mut SubtitlesEditor) {
        e.history.record(&e.cues, &e.tap, false);
    }

    #[test]
    fn editing_history_goes_back_and_forth() {
        let mut e = editor_with(vec![Cue { start: 1.0, end: 2.0, text: "a".into() }]);
        subtitles::move_cue(&mut e.cues, 0, 3.0);
        frame(&mut e);
        e.undo();
        assert_eq!(e.cues[0].start, 1.0);
        e.redo();
        assert_eq!(e.cues[0].start, 3.0);
        assert!(e.dirty());
    }

    #[test]
    fn undo_buttons_do_not_clear_the_redo_stack() {
        let mut e = editor_with(lyrics());
        let original = lyrics();
        subtitles::move_cue(&mut e.cues, 0, 5.0);
        frame(&mut e);
        subtitles::move_cue(&mut e.cues, 1, 6.0);
        frame(&mut e);
        // Two clicks on Annuler: the frame after each click records nothing.
        e.undo();
        frame(&mut e);
        assert_eq!(e.cues[1].start, 3.0);
        e.undo();
        frame(&mut e);
        assert_eq!(e.cues, original);
        assert!(!e.history.can_undo());
        // Redo twice gives back both moves.
        assert!(e.history.can_redo());
        e.redo();
        frame(&mut e);
        assert_eq!(e.cues[0].start, 5.0);
        e.redo();
        frame(&mut e);
        assert_eq!(e.cues[1].start, 6.0);
        assert!(!e.history.can_redo());
    }

    #[test]
    fn a_new_change_after_undo_clears_the_redo_stack() {
        let mut e = editor_with(lyrics());
        subtitles::move_cue(&mut e.cues, 0, 5.0);
        frame(&mut e);
        e.undo();
        frame(&mut e);
        subtitles::move_cue(&mut e.cues, 2, 8.0);
        frame(&mut e);
        assert!(!e.history.can_redo());
    }

    #[test]
    fn tap_marks_are_undone_one_by_one() {
        let mut e = editor_with(lyrics());
        let mut tap = Tap::from(0);
        let mut pressed = None;
        tap_frame(true, &mut tap, &mut e.cues, &mut pressed, &[(Key::T, true, false)], Some(10.0), 1.0);
        frame(&mut e);
        // The start mark carried the end along: 1.5 s, as the phrase was.
        assert_eq!((e.cues[0].start, e.cues[0].end), (10.0, 11.5));
        tap_frame(true, &mut tap, &mut e.cues, &mut pressed, &[(Key::Y, true, false)], Some(11.0), 1.5);
        frame(&mut e);
        assert_eq!((e.cues[0].start, e.cues[0].end), (10.0, 11.0));
        // Ctrl+Z removes the end mark only, the start mark stays.
        e.undo();
        frame(&mut e);
        assert_eq!((e.cues[0].start, e.cues[0].end), (10.0, 11.5));
        e.undo();
        frame(&mut e);
        assert_eq!(e.cues, lyrics());
    }

    #[test]
    fn undo_gives_back_the_tap_mode_of_the_step() {
        let mut e = editor_with(lyrics());
        e.tap = Tap::from(0);
        frame(&mut e);
        let mut pressed = None;
        tap_frame(true, &mut e.tap, &mut e.cues, &mut pressed, &[(Key::T, true, false)], Some(10.0), 1.0);
        frame(&mut e);
        tap_frame(true, &mut e.tap, &mut e.cues, &mut pressed, &[(Key::T, true, false)], Some(12.0), 1.5);
        frame(&mut e);
        assert_eq!(e.tap, Tap { next: 2, open: Some(1) });
        // Undoing the second mark: phrase 2 is the next one again, phrase 1 open again.
        e.undo();
        frame(&mut e);
        assert_eq!(e.tap, Tap { next: 1, open: Some(0) });
        assert_eq!(e.cues[1], lyrics()[1]);
        // Tapped again from there, phrase 2 gets the new mark.
        tap_frame(true, &mut e.tap, &mut e.cues, &mut pressed, &[(Key::T, true, false)], Some(13.0), 2.0);
        frame(&mut e);
        assert_eq!((e.cues[0].end, e.cues[1].start), (13.0, 13.0));
        e.undo();
        frame(&mut e);
        e.undo();
        frame(&mut e);
        assert_eq!(e.tap, Tap::from(0));
        assert_eq!(e.cues, lyrics());
        e.redo();
        assert_eq!(e.tap, Tap { next: 1, open: Some(0) });
    }

    #[test]
    fn another_file_with_unsaved_edits_replaces_nothing() {
        let dir = std::env::temp_dir().join(format!("projekt-subtitles-switch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.srt"), "1\n00:00:01,000 --> 00:00:02,000\nA\n").unwrap();
        std::fs::write(dir.join("b.srt"), "1\n00:00:05,000 --> 00:00:06,000\nB\n").unwrap();
        let env_a = Env { file: "a.srt".into(), folder: Some(dir.clone()), max_duration: 5.0, ..Env::default() };
        let env_b = Env { file: "b.srt".into(), ..env_a.clone() };
        let mut e = SubtitlesEditor::new(&env_a);
        subtitles::move_cue(&mut e.cues, 0, 3.0);
        frame(&mut e);
        e.follow_file_param(&env_b);
        assert!(e.file_switch_pending);
        assert_eq!((e.cues[0].start, e.cues[0].text.as_str()), (3.0, "A"));
        assert_eq!(e.loaded_file, "a.srt");
        // Saved in the file being edited, then the new file is read.
        e.save(false);
        assert!(std::fs::read_to_string(dir.join("a.srt")).unwrap().contains("00:00:03,000"));
        e.follow_file_param(&env_b);
        assert!(!e.file_switch_pending);
        assert_eq!(e.cues[0].text, "B");
        // Nothing unsaved: another file is read at once.
        e.follow_file_param(&env_a);
        assert_eq!(e.cues[0].text, "A");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_reload_is_a_single_undo_step() {
        let mut e = editor_with(lyrics());
        let mut reloaded = lyrics();
        reloaded[0].end = 9.0;
        let past = e.history.past.len();
        e.history.replace(&mut e.cues, &mut e.tap, reloaded.clone(), true);
        frame(&mut e);
        assert_eq!(e.history.past.len(), past + 1);
        assert_eq!(e.cues, reloaded);
        e.undo();
        assert_eq!(e.cues, lyrics());
        assert!(!e.history.can_undo());
    }

    #[test]
    fn a_release_after_the_mode_is_turned_off_ends_nothing() {
        let mut cues = lyrics();
        let mut tap = Tap::from(0);
        let mut pressed = None;
        tap_frame(true, &mut tap, &mut cues, &mut pressed, &[(Key::T, true, false)], Some(10.0), 1.0);
        assert_eq!(pressed, Some(1.0));
        // The mode is switched off while T is held: the press is forgotten.
        tap_frame(false, &mut tap, &mut cues, &mut pressed, &[], Some(10.5), 2.0);
        assert_eq!(pressed, None);
        // T released later, the mode on again: the open phrase stays open.
        let before = cues.clone();
        tap_frame(true, &mut tap, &mut cues, &mut pressed, &[(Key::T, false, false)], Some(12.0), 3.0);
        assert_eq!(cues, before);
        assert_eq!(tap.open, Some(0));
    }

    #[test]
    fn tap_hold_ends_the_phrase_and_a_short_press_does_not() {
        let mut cues = lyrics();
        let mut tap = Tap::from(0);
        let mut pressed = None;
        let press = |cues: &mut Vec<Cue>, tap: &mut Tap, pressed: &mut Option<f64>, t: f64, now: f64| {
            tap_frame(true, tap, cues, pressed, &[(Key::T, true, false)], Some(t), now)
        };
        let release = |cues: &mut Vec<Cue>, tap: &mut Tap, pressed: &mut Option<f64>, t: f64, now: f64| {
            tap_frame(true, tap, cues, pressed, &[(Key::T, false, false)], Some(t), now)
        };
        assert_eq!(press(&mut cues, &mut tap, &mut pressed, 10.0, 1.0).selected, Some(0));
        release(&mut cues, &mut tap, &mut pressed, 11.0, 1.5);
        assert_eq!((cues[0].start, cues[0].end), (10.0, 11.0));
        assert_eq!(press(&mut cues, &mut tap, &mut pressed, 12.0, 2.0).selected, Some(1));
        // Released after 0.1 s: a short press, the phrase stays open.
        release(&mut cues, &mut tap, &mut pressed, 12.1, 2.1);
        assert_eq!(tap.open, Some(1));
        // The next start closes the open phrase.
        assert_eq!(press(&mut cues, &mut tap, &mut pressed, 14.0, 3.0).selected, Some(2));
        assert_eq!(cues[1].end, 14.0);
        // Nothing left to tap: the press says so, once.
        let done = press(&mut cues, &mut tap, &mut pressed, 15.0, 3.5);
        assert!(done.all_tapped);
        assert_eq!(done.selected, None);
    }

    #[test]
    fn tap_marks_need_a_playhead_but_a_release_still_counts() {
        let mut cues = lyrics();
        let mut tap = Tap::from(0);
        let mut pressed = None;
        let result = tap_frame(true, &mut tap, &mut cues, &mut pressed, &[(Key::T, true, false)], None, 1.0);
        assert_eq!(result, TapResult::default());
        assert_eq!((tap.next, pressed), (0, None));
        assert_eq!(cues, lyrics());
        // T held, then the playhead is lost: the release forgets the press but places no end.
        tap_frame(true, &mut tap, &mut cues, &mut pressed, &[(Key::T, true, false)], Some(10.0), 2.0);
        tap_frame(true, &mut tap, &mut cues, &mut pressed, &[(Key::T, false, false)], None, 3.0);
        assert_eq!(tap.open, Some(0));
        assert_eq!(pressed, None);
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("projekt-editor-{}-{name}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn env_for(file: &std::path::Path) -> Env {
        Env { name: "test".into(), file: file.display().to_string(), max_duration: 5.0, ..Env::default() }
    }

    #[test]
    fn tap_is_off_while_the_document_is_in_error_or_the_editor_is_not_active() {
        let dir = temp_dir("tap-error");
        let file = dir.join("paroles.srt");
        std::fs::write(&file, "1\n00:00:01,000 --> 00:00:02,000\nUn\n").unwrap();
        let mut e = SubtitlesEditor::new(&env_for(&file));
        assert!(e.taps_enabled(true));
        assert!(!e.taps_enabled(false));
        // The file becomes unreadable: the reload fails, the old phrases stay but cannot be tapped.
        std::fs::write(&file, "1\nnot a time --> x\nUn\n").unwrap();
        e.load(&env_for(&file));
        assert!(e.doc.is_err() && !e.cues.is_empty());
        assert!(!e.taps_enabled(true));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_clean_editor_follows_the_disk_and_a_dirty_one_shows_the_conflict() {
        let dir = temp_dir("follow");
        let file = dir.join("paroles.srt");
        std::fs::write(&file, "1\n00:00:01,000 --> 00:00:02,000\nUn\n").unwrap();
        let env = env_for(&file);
        let mut e = SubtitlesEditor::new(&env);
        let external = "1\n00:00:03,000 --> 00:00:04,500\nUn mot de plus\n";
        std::fs::write(&file, external).unwrap();
        e.sync_with_disk(&env);
        assert_eq!(e.cues.len(), 1);
        assert_eq!(e.cues[0].start, 3.0);
        assert!(!e.dirty() && !e.conflict);
        // One undo step brings the previous phrases back.
        e.undo();
        assert_eq!(e.cues[0].start, 1.0);
        e.redo();
        // With unsaved edits: nothing is read again, the conflict is shown.
        e.cues[0].end = 6.0;
        std::fs::write(&file, "1\n00:00:05,000 --> 00:00:06,000\nAutre texte encore\n").unwrap();
        e.sync_with_disk(&env);
        assert!(e.conflict && e.dirty());
        assert_eq!(e.cues[0].end, 6.0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_writes_the_file_and_keeps_a_backup() {
        let dir = temp_dir("save");
        let file = dir.join("paroles.srt");
        let original = "1\n00:00:01,000 --> 00:00:02,000\nUn\n";
        std::fs::write(&file, original).unwrap();
        let mut e = SubtitlesEditor::new(&env_for(&file));
        e.cues[0].end = 2.5;
        let note = e.save(false);
        assert!(note.contains("paroles.srt"), "{note}");
        assert!(!e.dirty());
        assert!(std::fs::read_to_string(&file).unwrap().contains("00:00:01,000 --> 00:00:02,500"));
        assert_eq!(std::fs::read_to_string(dir.join("paroles.srt.bak")).unwrap(), original);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn saving_is_not_an_undo_step() {
        let dir = temp_dir("save-sort");
        let file = dir.join("paroles.srt");
        std::fs::write(&file, "1\n00:00:01,000 --> 00:00:02,000\nUn\n\n2\n00:00:03,000 --> 00:00:04,000\nDeux\n").unwrap();
        let mut e = SubtitlesEditor::new(&env_for(&file));
        // Moving the second phrase before the first: one step, then the save sorts them.
        e.cues[1].start = 0.5;
        frame(&mut e);
        e.save(false);
        frame(&mut e);
        assert_eq!(e.history.past.len(), 1);
        assert_eq!(e.cues[0].text, "Deux");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn closing_with_unsaved_edits_asks_first() {
        let dir = temp_dir("close");
        let file = dir.join("paroles.srt");
        std::fs::write(&file, "1\n00:00:01,000 --> 00:00:02,000\nUn\n").unwrap();
        let mut e = SubtitlesEditor::new(&env_for(&file));
        e.cues[0].end = 2.5;
        // Cancel: the editor stays, with its edits.
        let mut out = Outcome::default();
        e.answer_close(CloseChoice::Cancel, &mut out);
        assert!(!out.close && e.dirty() && !e.confirm_close);
        // Save: written, then closed.
        let mut out = Outcome::default();
        e.answer_close(CloseChoice::Save, &mut out);
        assert!(out.close && !e.dirty());
        assert!(std::fs::read_to_string(&file).unwrap().contains("00:00:02,500"));
        // Discard: closed, the file is left as it is.
        e.cues[0].end = 3.0;
        let mut out = Outcome::default();
        e.answer_close(CloseChoice::Discard, &mut out);
        assert!(out.close);
        assert!(std::fs::read_to_string(&file).unwrap().contains("00:00:02,500"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_failed_save_on_close_keeps_the_editor() {
        let dir = temp_dir("close-fail");
        let file = dir.join("paroles.srt");
        std::fs::write(&file, b"1\n00:00:01,000 --> 00:00:02,000\n\xC9t\xE9\n").unwrap();
        let mut e = SubtitlesEditor::new(&env_for(&file));
        e.cues[0].end = 2.5;
        let mut out = Outcome::default();
        e.answer_close(CloseChoice::Save, &mut out);
        assert!(!out.close && e.dirty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_lost_node_keeps_its_unsaved_edits_in_a_rescue_copy() {
        let dir = temp_dir("rescue");
        let file = dir.join("paroles.lrc");
        let original = "[00:01.000]Un\n[00:02.000]\n";
        std::fs::write(&file, original).unwrap();
        let env = env_for(&file);
        let mut editors = Editors::default();
        let node = NodeId(7);
        editors.open(node, &env);
        // Nothing unsaved: no copy, no message.
        assert_eq!(editors.close_lost(node), None);
        editors.open(node, &env);
        editors.open.get_mut(&node).unwrap().cues[0].end = 2.75;
        let note = editors.close_lost(node).expect("a warning");
        assert!(editors.ids().is_empty());
        let copies: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.to_string_lossy().contains(".secours-"))
            .collect();
        assert_eq!(copies.len(), 1, "{note}");
        assert!(copies[0].extension().is_some_and(|x| x == "lrc"));
        assert!(note.contains(&copies[0].display().to_string()), "{note}");
        assert!(std::fs::read_to_string(&copies[0]).unwrap().contains("[00:02.750]"));
        // The source file is left as it is.
        assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_rejects_a_file_that_is_not_utf8() {
        let dir = temp_dir("latin1");
        let file = dir.join("paroles.srt");
        let bytes = b"1\n00:00:01,000 --> 00:00:02,000\n\xC9t\xE9\n".to_vec();
        std::fs::write(&file, &bytes).unwrap();
        let mut e = SubtitlesEditor::new(&env_for(&file));
        e.cues[0].end = 2.5;
        let note = e.save(false);
        assert!(note.contains("UTF-8"), "{note}");
        assert!(e.dirty());
        assert!(!e.conflict);
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_conflict_is_kept_until_an_explicit_overwrite() {
        let dir = temp_dir("conflict");
        let file = dir.join("paroles.srt");
        std::fs::write(&file, "1\n00:00:01,000 --> 00:00:02,000\nUn\n").unwrap();
        let mut e = SubtitlesEditor::new(&env_for(&file));
        e.cues[0].end = 2.5;
        // Another editor changes the file meanwhile.
        let external = "1\n00:00:01,000 --> 00:00:02,000\nUn mot de plus\n";
        std::fs::write(&file, external).unwrap();
        let note = e.save(false);
        assert!(e.conflict);
        assert!(!note.is_empty());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), external);
        assert!(e.dirty());
        // Explicit overwrite: the version on disk is kept next to the file.
        e.save(true);
        assert!(!e.conflict);
        assert!(std::fs::read_to_string(&file).unwrap().contains("00:00:01,000 --> 00:00:02,500"));
        let copies: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("paroles.srt.externe-")))
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(std::fs::read_to_string(&copies[0]).unwrap(), external);
        std::fs::remove_dir_all(&dir).ok();
    }
}
