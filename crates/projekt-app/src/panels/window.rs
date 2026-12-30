//! The "Panels" window: tabs of panels, edit mode (grid, add / move / resize / properties) and
//! play mode. Docked in the graph editor area by default, or detached as an OS window, like the
//! code windows.
//!
//! Everything the user does is collected as [`Act`]s while drawing and applied afterwards, so the
//! graph is never borrowed while it changes. Every change is a graph command (undoable); the
//! gestures on a control are grouped by the history key of the parameter, one undo per gesture.

use egui::{Align, Context, Id, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2};
use projekt_engine::Engine;
use projekt_engine::cues::CueAction;
use projekt_graph::{Command, Graph, History, MidiTrigger, NodeId, Panel, PanelId, ParamKind, Widget, WidgetId, WidgetKind, WidgetTarget, registry};
use projekt_i18n::t;

use super::midi::{self, Triggers};
use super::play::{self, Draw, Mode, Outcome, Resolved};
use super::{grid, values};
use crate::cues_panel::CuePanel;
use crate::midi_learn::MidiLearn;
use crate::sync;
use crate::theme;

/// Size of a detached window (points).
const DETACHED_SIZE: [f32; 2] = [900.0, 640.0];
/// Share of the editor area a docked window opens at (each side).
const DOCKED_SHARE: f32 = 0.8;
/// Columns of the panels the "+" menu offers.
const COLUMN_CHOICES: [u32; 5] = [4, 6, 8, 12, 16];
/// Gap between the cells, and between a cell and the edge of the grid (points).
const GAP: f32 = theme::GUTTER;
/// Size limits of a cell (points): large enough to be read and played from a distance.
const CELL_MIN: f32 = 28.0;
const CELL_MAX: f32 = 150.0;
/// Empty rows kept under the widgets to drop new ones on (edit mode).
const SPARE_ROWS: u32 = 3;
/// Height kept under the grid for the properties of the selected widget (edit mode).
const PROPERTIES_ROOM: f32 = 170.0;
/// Side of the resize handle of a widget in edit mode (points).
const HANDLE: f32 = theme::SPACE_XL;

/// What the window needs from the application.
pub struct Env<'a> {
    pub history: &'a mut History,
    pub engine: &'a Engine,
    pub cues: &'a mut CuePanel,
    pub learn: &'a mut MidiLearn,
    /// Counter of the mouse gestures (see `sync::set`).
    pub gesture: u64,
    /// False while the performance view locks the MIDI learn: the learning actions are refused.
    pub learn_allowed: bool,
}

/// What a frame of drawing asks for.
enum Act {
    Cmd(Command, Option<String>),
    /// Sets a parameter: one undo step per gesture.
    Set(NodeId, String, projekt_graph::ParamValue),
    /// A pad, GO or back was fired by the interface.
    Fire(PanelId, WidgetId),
    /// Teach the setting `(node, binding key)` a MIDI control.
    LearnParam(NodeId, String),
    LearnTrigger(PanelId, WidgetId),
    SelectPanel(PanelId),
}

/// What the buttons of the header asked for the window.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Keep,
    Detach,
    Dock,
}

/// A move or a resize in progress, in edit mode.
#[derive(Clone, Copy)]
struct Edit {
    widget: WidgetId,
    resize: bool,
    cell: [u32; 2],
    span: [u32; 2],
}

/// "Add to the panel" menu opened by a right click on a setting of the parameters panel.
struct AddRequest {
    node: NodeId,
    param: String,
    pos: Pos2,
    frame: u64,
}

/// The window of the control panels.
pub struct PanelsWindow {
    /// Window shown (View menu).
    pub open: bool,
    detached: bool,
    selected: Option<PanelId>,
    edit: bool,
    selected_widget: Option<WidgetId>,
    renaming: Option<(PanelId, String)>,
    interaction: Option<Edit>,
    /// Momentary button held down, and the serial that groups its press and release.
    held: Option<WidgetId>,
    /// The held button was drawn in Play mode this frame (else it is released at the next frame).
    held_seen: bool,
    press_serial: u64,
    triggers: Triggers,
    add_request: Option<AddRequest>,
}

impl Default for PanelsWindow {
    fn default() -> Self {
        Self {
            open: false,
            detached: false,
            selected: None,
            edit: false,
            selected_widget: None,
            renaming: None,
            interaction: None,
            held: None,
            held_seen: false,
            press_serial: 0,
            triggers: Triggers::default(),
            add_request: None,
        }
    }
}

fn viewport_id() -> ViewportId {
    ViewportId::from_hash_of("projekt-panels")
}

/// Rectangle of the cells `cell` / `span` of a grid whose top left corner is `origin`, the cells
/// being `size` (width, height) points.
fn cell_rect(origin: Pos2, cell: [u32; 2], span: [u32; 2], size: Vec2) -> Rect {
    let pitch = size + vec2(GAP, GAP);
    let min = origin + vec2(cell[0] as f32 * pitch.x, cell[1] as f32 * pitch.y);
    Rect::from_min_size(min, vec2(span[0] as f32 * pitch.x - GAP, span[1] as f32 * pitch.y - GAP))
}

/// Width of a cell for a grid of `columns` columns filling `width` points: the grid takes the
/// whole width (no empty column on the right), never narrower than [`CELL_MIN`].
fn cell_width(width: f32, columns: u32) -> f32 {
    ((width - GAP * columns.saturating_sub(1) as f32) / columns.max(1) as f32).max(CELL_MIN)
}

/// Height of a row of a grid that scrolls (edit mode): square cells, within the limits.
fn row_height(cell_width: f32) -> f32 {
    cell_width.clamp(CELL_MIN, CELL_MAX)
}

/// Height of a row that holds only text (labels) in a panel fitted to its area (points): one line
/// of heading, not a cell.
const TEXT_ROW: f32 = theme::TEXT_HEADING * play::LINE + theme::SPACE_M;

/// For each of the `rows` first rows: true when at least one widget covers it and all the widgets
/// covering it are texts (labels). Such a row takes [`TEXT_ROW`] in a fitted panel.
fn text_rows(widgets: &[Widget], rows: u32) -> Vec<bool> {
    (0..rows)
        .map(|y| {
            let mut covering = widgets.iter().filter(|w| w.cell[1] <= y && y < w.cell[1] + w.span[1]).peekable();
            covering.peek().is_some() && covering.all(|w| w.kind == WidgetKind::Label)
        })
        .collect()
}

/// Size (width, height) of a cell for a panel that must fit whole in `width` x `height` points
/// without scrolling (play mode): the columns take the whole width, the rows share the height, the
/// text rows taking [`TEXT_ROW`]. A cell is never taller than wide nor smaller than [`CELL_MIN`].
fn fit_cell_size(width: f32, height: f32, columns: u32, text: &[bool]) -> Vec2 {
    let w = cell_width(width, columns);
    let texts = text.iter().filter(|t| **t).count() as f32;
    let cells = text.len() as f32 - texts;
    let by_height = if cells > 0.0 { (height + GAP - texts * (TEXT_ROW + GAP)) / cells - GAP } else { f32::INFINITY };
    vec2(w, by_height.min(w).max(CELL_MIN))
}

/// Top of each row (from 0) and, last, the bottom of the grid plus one gap: a text row takes
/// [`TEXT_ROW`], the others `size` (the height of a cell).
fn row_tops(text: &[bool], size: f32) -> Vec<f32> {
    let mut tops = Vec::with_capacity(text.len() + 1);
    let mut y = 0.0;
    tops.push(y);
    for t in text {
        y += if *t { TEXT_ROW } else { size } + GAP;
        tops.push(y);
    }
    tops
}

/// Like [`cell_rect`] with rows of their own heights (see [`row_tops`]).
fn span_rect(origin: Pos2, cell: [u32; 2], span: [u32; 2], size: Vec2, tops: &[f32]) -> Rect {
    let x = cell_rect(origin, cell, span, size);
    let last = tops.len().saturating_sub(1);
    let top = tops[(cell[1] as usize).min(last)];
    let bottom = tops[((cell[1] + span[1]) as usize).min(last)] - GAP;
    Rect::from_min_max(pos2(x.min.x, origin.y + top), pos2(x.max.x, origin.y + bottom.max(top)))
}

/// Key of the binding of a control (a colour component has its own key); `None` when the
/// setting cannot be bound to one MIDI control (an XY pad, a boolean, a vector component).
fn learn_key(info: &play::ParamInfo) -> Option<String> {
    match (info.kind, info.component) {
        (ParamKind::Float | ParamKind::Int, None) => Some(info.param.clone()),
        (ParamKind::Color, Some(c)) => Some(projekt_graph::color_component_key(&info.param, usize::from(c))),
        _ => None,
    }
}

/// Letter of a component for a caption ("R", "X"...).
fn component_letter(kind: ParamKind, c: u8) -> &'static str {
    match (kind, c) {
        (ParamKind::Color, 0) => "R",
        (ParamKind::Color, 1) => "G",
        (ParamKind::Color, 2) => "B",
        (ParamKind::Color, _) => "A",
        (_, 0) => "X",
        (_, 1) => "Y",
        _ => "Z",
    }
}

/// Name of a widget type.
pub fn kind_name(kind: WidgetKind) -> String {
    match kind {
        WidgetKind::Fader => t!("panels.kind.fader"),
        WidgetKind::FaderHorizontal => t!("panels.kind.fader_horizontal"),
        WidgetKind::Knob => t!("panels.kind.knob"),
        WidgetKind::Button => t!("panels.kind.button"),
        WidgetKind::Toggle => t!("panels.kind.toggle"),
        WidgetKind::Xy => t!("panels.kind.xy"),
        WidgetKind::PresetPad => t!("panels.kind.preset_pad"),
        WidgetKind::CueGo => t!("panels.kind.cue_go"),
        WidgetKind::CueBack => t!("panels.kind.cue_back"),
        WidgetKind::Label => t!("panels.kind.label"),
    }
}

/// The widget types of the "Add" menu, in order.
const ADD_KINDS: [WidgetKind; 10] = [
    WidgetKind::Fader,
    WidgetKind::FaderHorizontal,
    WidgetKind::Knob,
    WidgetKind::Xy,
    WidgetKind::Button,
    WidgetKind::Toggle,
    WidgetKind::PresetPad,
    WidgetKind::CueGo,
    WidgetKind::CueBack,
    WidgetKind::Label,
];

/// A new widget of `kind` placed on the first free cells of `panel`.
fn new_widget(panel: &Panel, kind: WidgetKind, target: Option<WidgetTarget>, label: String) -> Widget {
    let span = grid::default_span(kind, panel.columns);
    let cell = grid::first_free(&panel.widgets, span, panel.columns).unwrap_or([0, grid::rows_used(&panel.widgets)]);
    let mut w = Widget::new(kind, cell);
    w.span = span;
    w.target = target;
    w.label = label;
    w
}

/// Widget for the setting `param` of `node`, of the type `kind` driving `component`.
fn param_widget(g: &Graph, panel: &Panel, node: NodeId, param: &str, kind: WidgetKind, component: Option<u8>) -> Option<Widget> {
    let n = g.node(node)?;
    let def = registry().get(&n.kind)?.param(param)?;
    let mut label = def.label.clone();
    if let (Some(c), true) = (component, kind != WidgetKind::Xy) {
        label = format!("{label} {}", component_letter(def.type_, c));
    }
    Some(new_widget(panel, kind, Some(WidgetTarget::Param { node, param: param.to_string(), component }), label))
}

/// Command that adds `widget` to the panel `target` (a new panel when `None`, created with the
/// widget in it).
fn add_command(g: &Graph, target: Option<PanelId>, widget: Widget) -> Command {
    match target.and_then(|id| g.panel(id)) {
        Some(p) => Command::AddWidget { panel: p.id, widget },
        None => {
            let mut panel = Panel::new(t!("panels.default.name", n = g.next_panel_id().0), 8);
            let mut widget = widget;
            let span = grid::default_span(widget.kind, panel.columns);
            widget.cell = [0, 0];
            widget.span = span;
            panel.widgets.push(widget);
            Command::AddPanel { panel }
        }
    }
}

impl PanelsWindow {
    /// Forgets everything about the open project (another one is loaded).
    pub fn reset(&mut self) {
        *self = Self { open: self.open, detached: self.detached, ..Self::default() };
    }

    /// Asks for the "Add to the panel" menu of the setting `param` of `node` at `pos` (right
    /// click in the parameters panel).
    pub fn request_add(&mut self, ctx: &Context, node: NodeId, param: String, pos: Pos2) {
        self.add_request = Some(AddRequest { node, param, pos, frame: ctx.cumulative_frame_nr() });
    }

    /// The panel shown: the selected one, else the first.
    fn current<'g>(&self, g: &'g Graph) -> Option<&'g Panel> {
        self.selected.and_then(|id| g.panel(id)).or_else(|| g.panels().first())
    }

    // --- MIDI and firing ---------------------------------------------------------------------

    /// Once per frame, whether the window is shown or not: reads the MIDI controls, fires the pads
    /// that listen to them and teaches a widget the control it waits for. `learn_busy`: a setting
    /// is learning a control (the messages belong to it). Returns the errors to report.
    pub fn frame(&mut self, ctx: &Context, history: &mut History, cues: &mut CuePanel, learn_busy: bool, learn_allowed: bool) -> Vec<String> {
        let mut errors = Vec::new();
        if !learn_allowed {
            self.triggers.cancel_learning();
        }
        self.release_unseen_held(history, &mut errors);
        let wake = {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        self.triggers.sync(history.graph(), wake);
        let heard = self.triggers.heard();
        let now = std::time::Instant::now();
        if !learn_busy {
            for h in heard {
                if learn_allowed
                    && let Some((panel, widget)) = self.triggers.learning.take()
                {
                    let updated = history.graph().panel(panel).and_then(|p| p.widget(widget)).cloned().map(|mut w| {
                        w.midi = Some(midi::trigger_from(&h));
                        w
                    });
                    if let Some(w) = updated
                        && let Err(e) = sync::apply(history, Command::UpdateWidget { panel, widget: w }, None)
                    {
                        errors.push(e);
                    }
                    continue;
                }
                for (panel, widget) in midi::fired_by(history.graph(), &h) {
                    if self.triggers.allow(widget, now)
                        && let Err(e) = self.fire(history, cues, panel, widget)
                    {
                        errors.push(e);
                    }
                }
            }
        }
        errors
    }

    /// Releases a momentary button still held although it was not drawn in Play mode during the last
    /// frame (panel changed, window closed, view or edit mode entered): its release was never seen.
    fn release_unseen_held(&mut self, history: &mut History, errors: &mut Vec<String>) {
        if std::mem::take(&mut self.held_seen) {
            return;
        }
        let Some(id) = self.held.take() else { return };
        let Some(w) = history.graph().panels().iter().find_map(|p| p.widget(id)).cloned() else { return };
        let r = play::resolve(history.graph(), None, &w);
        let Some(info) = r.param else { return };
        if let Some(v) = values::with_scalar(&info.value, info.component, 0.0) {
            let key = self.button_key(id);
            if let Err(e) = sync::apply(history, Command::SetParam { node: info.node, param: info.param, value: v }, Some(&key)) {
                errors.push(e);
            }
        }
    }

    /// Fires a pad, GO or back: the recall and the cue steps of the presets and cues window.
    fn fire(&mut self, history: &mut History, cues: &mut CuePanel, panel: PanelId, widget: WidgetId) -> Result<(), String> {
        let Some(w) = history.graph().panel(panel).and_then(|p| p.widget(widget)).cloned() else { return Ok(()) };
        match (w.kind, &w.target) {
            (WidgetKind::PresetPad, Some(WidgetTarget::Preset { preset })) => {
                let (fade, curve) = values::pad_fade(history.graph().show().cues(), *preset);
                cues.trigger(history, CueAction::Recall { preset: *preset, fade, curve })?;
            }
            (WidgetKind::CueGo, _) => {
                cues.trigger(history, CueAction::Next)?;
            }
            (WidgetKind::CueBack, _) => {
                cues.trigger(history, CueAction::Previous)?;
            }
            _ => {}
        }
        Ok(())
    }

    // --- Window ------------------------------------------------------------------------------

    /// Shows the window (docked inside `area`, the graph editor, or the whole window when it is
    /// not displayed; detached as an OS window) and the "Add to the panel" menu. Returns the
    /// errors to report.
    pub fn show(&mut self, ctx: &Context, area: Option<Rect>, env: &mut Env) -> Vec<String> {
        let mut errors = self.add_menu(ctx, env.history);
        if !self.open {
            return errors;
        }
        let title = t!("panels.window.title");
        let mut step = Step::Keep;
        if self.detached {
            let builder = crate::icon::apply(ViewportBuilder::default().with_title(title).with_inner_size(DETACHED_SIZE));
            ctx.show_viewport_immediate(viewport_id(), builder, |ui, _class| {
                if ui.ctx().input(|i| i.viewport().close_requested()) {
                    // The close button of the OS window re-docks the window instead of losing it.
                    ui.ctx().send_viewport_cmd(ViewportCommand::CancelClose);
                    step = Step::Dock;
                }
                let (asked, e) = egui::CentralPanel::default().show(ui, |ui| self.contents(ui, env, true)).inner;
                errors.extend(e);
                if step == Step::Keep {
                    step = asked;
                }
            });
        } else {
            let bounds = area.unwrap_or_else(|| ctx.content_rect());
            let mut open = true;
            // Large enough for a panel to be played: most of the editor, at most the detached size.
            let size = vec2((bounds.width() * DOCKED_SHARE).min(DETACHED_SIZE[0]), (bounds.height() * DOCKED_SHARE).min(DETACHED_SIZE[1]));
            egui::Window::new(title)
                .id(Id::unique("panels-window"))
                // Above the editor's own layers (frames and notes of the graph are painted on the
                // middle layers too), so that nothing of the graph shows through the window.
                .order(egui::Order::Foreground)
                .open(&mut open)
                .resizable(true)
                .default_size(size)
                .default_pos(bounds.center() - size / 2.0)
                .constrain_to(bounds)
                .show(ctx, |ui| {
                    let (asked, e) = self.contents(ui, env, false);
                    errors.extend(e);
                    step = asked;
                });
            if !open {
                self.open = false;
                self.edit = false;
            }
        }
        match step {
            Step::Detach => self.detached = true,
            Step::Dock => self.detached = false,
            Step::Keep => {}
        }
        errors
    }

    /// Content of the window: header, tabs, grid, properties. Returns what the header asked and
    /// the errors of the commands applied.
    fn contents(&mut self, ui: &mut Ui, env: &mut Env, detached: bool) -> (Step, Vec<String>) {
        let mut acts: Vec<Act> = Vec::new();
        let mut step = Step::Keep;
        if self.selected.is_none_or(|id| env.history.graph().panel(id).is_none()) {
            self.selected = env.history.graph().panels().first().map(|p| p.id);
        }
        // Header: tabs on the left, tools on the right.
        ui.horizontal(|ui| {
            self.tabs(ui, env.history.graph(), &mut acts);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if detached {
                    if theme::icon_button(ui, egui_phosphor::regular::ARROW_SQUARE_IN, &t!("panels.window.dock")).clicked() {
                        step = Step::Dock;
                    }
                } else if theme::icon_button(ui, egui_phosphor::regular::ARROW_SQUARE_OUT, &t!("panels.window.detach")).clicked() {
                    step = Step::Detach;
                }
                let pencil = egui::Button::new(RichText::new(egui_phosphor::regular::PENCIL_SIMPLE).size(theme::PANEL_ICON)).selected(self.edit);
                if ui.add(pencil).on_hover_text(if self.edit { t!("panels.edit.stop") } else { t!("panels.edit.start") }).clicked() {
                    self.edit = !self.edit;
                    self.interaction = None;
                }
            });
        });
        ui.separator();

        let panel = self.current(env.history.graph()).cloned();
        match panel {
            None => {
                ui.add_space(theme::SPACE_XL);
                ui.vertical_centered(|ui| {
                    ui.label(t!("panels.empty"));
                    self.new_panel_menu(ui, &mut acts, env.history.graph());
                });
            }
            Some(panel) => {
                if self.edit {
                    self.edit_bar(ui, env.history.graph(), &panel, &mut acts);
                }
                let learn_allowed = env.learn_allowed;
                self.grid(ui, env, &panel, learn_allowed, &mut acts);
                if self.edit
                    && let Some(w) = self.selected_widget.and_then(|id| panel.widget(id))
                {
                    ui.separator();
                    self.properties(ui, env, &panel, w, &mut acts);
                }
            }
        }
        // Escape stops waiting for a MIDI control.
        if (self.triggers.learning.is_some() || env.learn.is_waiting()) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.triggers.cancel_learning();
            env.learn.cancel();
        }
        let errors = self.apply(env, acts, ui.ctx());
        (step, errors)
    }

    /// The panels in play mode only, for the performance view: tabs to choose the panel (no
    /// rename, delete or creation) and the grid, never the edit mode. Returns the errors.
    pub fn embedded(&mut self, ui: &mut Ui, env: &mut Env) -> Vec<String> {
        self.edit = false;
        self.triggers.cancel_learning();
        self.interaction = None;
        self.selected_widget = None;
        self.renaming = None;
        let mut acts: Vec<Act> = Vec::new();
        if self.selected.is_none_or(|id| env.history.graph().panel(id).is_none()) {
            self.selected = env.history.graph().panels().first().map(|p| p.id);
        }
        let g = env.history.graph();
        let current = self.current(g).map(|p| p.id);
        // Tabs only to choose between panels: a single panel needs no tab above it.
        if g.panels().len() > 1 {
            ui.horizontal_wrapped(|ui| {
                for p in g.panels() {
                    if ui.selectable_label(current == Some(p.id), &p.name).clicked() {
                        acts.push(Act::SelectPanel(p.id));
                    }
                }
            });
        }
        if let Some(panel) = self.current(g).cloned() {
            // Play mode in the performance view: no MIDI learn entry in the menus.
            self.grid(ui, env, &panel, false, &mut acts);
        } else {
            ui.weak(t!("panels.empty"));
        }
        self.apply(env, acts, ui.ctx())
    }

    /// Id of the panel shown (remembered by the performance view).
    pub fn selected_panel(&self) -> Option<PanelId> {
        self.selected
    }

    /// Shows the panel `id` (when it exists).
    pub fn select_panel(&mut self, id: PanelId) {
        self.selected = Some(id);
    }

    #[cfg(test)]
    pub fn triggers_for_test(&mut self) -> &mut Triggers {
        &mut self.triggers
    }

    /// Leaves the edit mode (the performance view locks it).
    pub fn stop_editing(&mut self) {
        self.edit = false;
        self.triggers.cancel_learning();
        self.interaction = None;
        self.selected_widget = None;
    }

    /// Instant of the last MIDI message heard, for the performance view's indicator.
    pub fn midi_heard_at(&self) -> Option<std::time::Instant> {
        self.triggers.last_heard
    }

    /// Keeps the MIDI listener on even without triggers, so the indicator can blink.
    pub fn monitor_midi(&mut self, on: bool) {
        self.triggers.monitor = on;
    }

    /// Applies what the drawing asked for.
    fn apply(&mut self, env: &mut Env, acts: Vec<Act>, ctx: &Context) -> Vec<String> {
        let mut errors = Vec::new();
        for a in acts {
            let r = match a {
                Act::Cmd(c, key) => sync::apply(env.history, c, key.as_deref()).map(|_| ()),
                Act::Set(node, param, value) => sync::set(env.history, node, &param, value, env.gesture),
                Act::Fire(panel, widget) => self.fire(env.history, env.cues, panel, widget),
                Act::LearnParam(_, _) | Act::LearnTrigger(_, _) if !env.learn_allowed => Err(t!("midi_learn.locked").to_string()),
                Act::LearnParam(node, key) => {
                    self.triggers.cancel_learning();
                    let ctx = ctx.clone();
                    env.learn.arm(Some((node, key)), move || ctx.request_repaint());
                    Ok(())
                }
                Act::LearnTrigger(panel, widget) => {
                    env.learn.cancel();
                    let ctx = ctx.clone();
                    self.triggers.learn(panel, widget, move || ctx.request_repaint());
                    Ok(())
                }
                Act::SelectPanel(id) => {
                    self.selected = Some(id);
                    self.selected_widget = None;
                    self.interaction = None;
                    Ok(())
                }
            };
            if let Err(e) = r {
                errors.push(e);
            }
        }
        errors
    }

    // --- Tabs --------------------------------------------------------------------------------

    fn tabs(&mut self, ui: &mut Ui, g: &Graph, acts: &mut Vec<Act>) {
        let current = self.current(g).map(|p| p.id);
        for p in g.panels() {
            if let Some((id, text)) = &mut self.renaming
                && *id == p.id
            {
                let r = ui.add(egui::TextEdit::singleline(text).desired_width(110.0));
                r.request_focus();
                if r.lost_focus() {
                    let name = text.trim().to_string();
                    if !name.is_empty() && name != p.name {
                        acts.push(Act::Cmd(Command::RenamePanel { id: p.id, name }, None));
                    }
                    self.renaming = None;
                }
                continue;
            }
            let r = ui.selectable_label(current == Some(p.id), &p.name);
            if r.clicked() {
                acts.push(Act::SelectPanel(p.id));
            }
            if r.double_clicked() {
                self.renaming = Some((p.id, p.name.clone()));
            }
            r.context_menu(|ui| {
                theme::menu_padding(ui);
                if ui.button(t!("panels.tab.rename")).clicked() {
                    self.renaming = Some((p.id, p.name.clone()));
                    ui.close();
                }
                if ui.button(t!("panels.tab.delete")).clicked() {
                    acts.push(Act::Cmd(Command::RemovePanel { id: p.id }, None));
                    ui.close();
                }
            });
        }
        self.new_panel_menu(ui, acts, g);
    }

    /// "+" menu: a new panel with the chosen number of columns.
    fn new_panel_menu(&mut self, ui: &mut Ui, acts: &mut Vec<Act>, g: &Graph) {
        ui.menu_button(egui_phosphor::regular::PLUS, |ui| {
            theme::menu_padding(ui);
            ui.label(RichText::new(t!("panels.new.title")).strong());
            for columns in COLUMN_CHOICES {
                if ui.button(t!("panels.new.columns", n = columns)).clicked() {
                    let panel = Panel::new(t!("panels.default.name", n = g.next_panel_id().0), columns);
                    acts.push(Act::Cmd(Command::AddPanel { panel }, None));
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text(t!("panels.new.tooltip"));
    }

    // --- Edit mode: add menu -----------------------------------------------------------------

    /// Edit toolbar: the "Add a widget" menu and the tools of the current panel.
    fn edit_bar(&mut self, ui: &mut Ui, g: &Graph, panel: &Panel, acts: &mut Vec<Act>) {
        // Wrapped: the hint goes under the menu in a narrow window rather than past its edge.
        ui.horizontal_wrapped(|ui| {
            ui.menu_button(format!("{} {}", egui_phosphor::regular::PLUS, t!("panels.add.title")), |ui| {
                theme::menu_padding(ui);
                for kind in ADD_KINDS {
                    self.add_entry(ui, g, panel, kind, acts);
                }
            });
            ui.weak(t!("panels.edit.hint"));
        });
    }

    /// One entry of the add menu: a type, then (for a control) the setting picked in a
    /// node > setting list, or (for a pad) the preset.
    fn add_entry(&mut self, ui: &mut Ui, g: &Graph, panel: &Panel, kind: WidgetKind, acts: &mut Vec<Act>) {
        let add = |w: Widget| Act::Cmd(Command::AddWidget { panel: panel.id, widget: w }, None);
        match kind {
            WidgetKind::PresetPad => {
                ui.menu_button(kind_name(kind), |ui| {
                    theme::menu_padding(ui);
                    if g.show().presets().is_empty() {
                        ui.weak(t!("panels.add.no_preset"));
                    }
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        for p in g.show().presets() {
                            if ui.button(&p.name).clicked() {
                                acts.push(add(new_widget(panel, kind, Some(WidgetTarget::Preset { preset: p.id }), p.name.clone())));
                                ui.close();
                            }
                        }
                    });
                });
            }
            WidgetKind::CueGo | WidgetKind::CueBack | WidgetKind::Label => {
                if ui.button(kind_name(kind)).clicked() {
                    acts.push(add(new_widget(panel, kind, None, String::new())));
                    ui.close();
                }
            }
            _ => {
                ui.menu_button(kind_name(kind), |ui| {
                    theme::menu_padding(ui);
                    let mut nodes: Vec<&projekt_graph::Node> = g.nodes().collect();
                    nodes.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                    let mut any = false;
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for n in nodes {
                            let Some(def) = registry().get(&n.kind) else { continue };
                            let params: Vec<_> = def.params.iter().filter(|p| !p.hidden && values::accepts(kind, p.type_, !p.choices.is_empty())).collect();
                            if params.is_empty() {
                                continue;
                            }
                            any = true;
                            ui.menu_button(&n.name, |ui| {
                                theme::menu_padding(ui);
                                for p in params {
                                    if ui.button(&p.label).clicked() {
                                        let component = values::default_component(kind, p.type_);
                                        if let Some(w) = param_widget(g, panel, n.id, &p.id, kind, component) {
                                            acts.push(add(w));
                                        }
                                        ui.close();
                                    }
                                }
                            });
                        }
                    });
                    if !any {
                        ui.weak(t!("panels.add.no_setting"));
                    }
                });
            }
        }
    }

    /// The "Add to the panel" menu of a right click on a setting of the parameters panel.
    fn add_menu(&mut self, ctx: &Context, history: &mut History) -> Vec<String> {
        let Some(req) = &self.add_request else { return Vec::new() };
        let g = history.graph();
        let def = g.node(req.node).and_then(|n| registry().get(&n.kind)).and_then(|k| k.param(&req.param));
        let Some(def) = def else {
            self.add_request = None;
            return Vec::new();
        };
        let options = values::options(def.type_, !def.choices.is_empty());
        let mut chosen: Option<(Option<PanelId>, WidgetKind, Option<u8>)> = None;
        egui::Area::new(Id::unique("panels-add-menu")).order(egui::Order::Foreground).fixed_pos(req.pos).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                theme::menu_padding(ui);
                ui.label(RichText::new(t!("panels.add_to.title")).strong());
                let panels = g.panels();
                let list = |ui: &mut Ui, target: Option<PanelId>, chosen: &mut Option<(Option<PanelId>, WidgetKind, Option<u8>)>| {
                    for (kind, component) in &options {
                        let mut text = kind_name(*kind);
                        if let (Some(c), true) = (component, *kind != WidgetKind::Xy) {
                            text = format!("{text} {}", component_letter(def.type_, *c));
                        }
                        if ui.button(text).clicked() {
                            *chosen = Some((target, *kind, *component));
                        }
                    }
                };
                if options.is_empty() {
                    ui.weak(t!("panels.add_to.unsupported"));
                } else if panels.len() <= 1 {
                    list(ui, panels.first().map(|p| p.id), &mut chosen);
                } else {
                    for p in panels {
                        ui.menu_button(&p.name, |ui| list(ui, Some(p.id), &mut chosen));
                    }
                    ui.menu_button(t!("panels.add_to.new_panel"), |ui| list(ui, None, &mut chosen));
                }
            });
        });
        let frame = ctx.cumulative_frame_nr();
        // A click anywhere but on the menu or one of its submenus (popups share the foreground layer).
        let outside = frame > req.frame
            && ctx.input(|i| i.pointer.any_click())
            && ctx.input(|i| i.pointer.latest_pos()).is_none_or(|p| ctx.layer_id_at(p).is_none_or(|l| l.order < egui::Order::Foreground));
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let (node, param) = (req.node, req.param.clone());
        let mut errors = Vec::new();
        if let Some((target, kind, component)) = chosen {
            self.add_request = None;
            let panel = target.and_then(|id| g.panel(id)).cloned().unwrap_or_else(|| Panel::new("", 8));
            if let Some(w) = param_widget(g, &panel, node, &param, kind, component) {
                let command = add_command(g, target, w);
                let created = matches!(command, Command::AddPanel { .. });
                let next = g.next_panel_id();
                match sync::apply(history, command, None) {
                    Ok(_) => {
                        self.open = true;
                        self.selected = Some(target.filter(|_| !created).unwrap_or(next));
                    }
                    Err(e) => errors.push(e),
                }
            }
        } else if outside || escape {
            self.add_request = None;
        }
        errors
    }

    // --- Grid --------------------------------------------------------------------------------

    fn grid(&mut self, ui: &mut Ui, env: &mut Env, panel: &Panel, learn_allowed: bool, acts: &mut Vec<Act>) {
        let g = env.history.graph();
        // Play mode: the whole panel fits in the area, no spare row, the columns take the width and
        // the rows the height, a text row takes one line. Edit mode: square cells and spare rows
        // to drop new widgets on, the grid scrolls.
        let fit = !self.edit;
        let rows = if fit { grid::rows_used(&panel.widgets).max(1) } else { (grid::rows_used(&panel.widgets) + SPARE_ROWS).max(4) };
        let text = if fit { text_rows(&panel.widgets, rows) } else { vec![false; rows as usize] };
        // Inside the surface of the grid: its margin is one gutter on each side.
        // Edit mode keeps room under the grid for the properties of the selected widget; the grid
        // takes exactly the rest (it never shrinks the window frame after frame).
        let selected = self.selected_widget.is_some_and(|id| panel.widget(id).is_some());
        let max_height = if self.edit && selected { (ui.available_height() - PROPERTIES_ROOM).max(PROPERTIES_ROOM) } else { ui.available_height() };
        let width = ui.available_width() - 2.0 * GAP;
        let size = if fit {
            fit_cell_size(width, max_height - 2.0 * GAP, panel.columns, &text)
        } else {
            let w = cell_width(width - ui.spacing().scroll.bar_width - ui.spacing().scroll.bar_inner_margin, panel.columns);
            vec2(w, row_height(w))
        };
        let tops = row_tops(&text, size.y);
        let fine = ui.input(|i| i.modifiers.shift);
        let status = env.cues.player.status(g);
        let fading = env.cues.player.fading_preset();
        let cue_names: Vec<String> = (0..g.show().cues().len()).filter_map(|i| crate::performance_view::cue_title(g, i)).collect();
        let resolved: Vec<Resolved> = panel.widgets.iter().map(|w| play::resolve(g, Some(env.engine), w)).collect();
        // The sizes of the names, agreed on by the whole panel (same role, same size).
        let sizes = {
            let p = ui.painter();
            let measure = |text: &str, size: f32| p.layout_no_wrap(text.to_string(), egui::FontId::proportional(size), egui::Color32::WHITE).size().x;
            let origin = Pos2::ZERO;
            play::panel_text(panel.widgets.iter().zip(&resolved).filter_map(|(w, r)| {
                let rect = span_rect(origin, w.cell, w.span, size, &tops);
                if play::is_face(w.kind) {
                    Some((w.kind, play::face_size(w, r, rect, status, &cue_names, &measure)))
                } else if play::is_headed(w.kind) {
                    Some((w.kind, play::header_size(w, r, rect, &measure)))
                } else {
                    None
                }
            }))
        };
        theme::frame_panel_grid().show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(("panel-grid", panel.id.0)).max_height(max_height - 2.0 * GAP).auto_shrink([false, fit]).show(ui, |ui| {
                let total = vec2(grid_width(size.x, panel.columns), tops.last().copied().unwrap_or(0.0) - GAP);
                let (area, _) = ui.allocate_exact_size(total, Sense::hover());
                let origin = area.min;
                let p = ui.painter_at(area);
                if self.edit {
                    // The free cells only: a guide never shows through a widget.
                    for y in 0..rows {
                        for x in (0..panel.columns).filter(|x| !grid::collides(&panel.widgets, None, [*x, y], [1, 1])) {
                            p.rect_stroke(cell_rect(origin, [x, y], [1, 1], size), theme::RADIUS_SMALL, Stroke::new(theme::STROKE, theme::GRID), StrokeKind::Inside);
                        }
                    }
                }
                for (w, r) in panel.widgets.iter().zip(&resolved) {
                    let rect = span_rect(origin, w.cell, w.span, size, &tops);
                    // The pad lit is the one of the preset fading in, whatever asked for it.
                    let lit = matches!((&w.target, fading), (Some(WidgetTarget::Preset { preset }), Some(l)) if *preset == l);
                    let mode = if self.edit { Mode::Display } else { Mode::Play };
                    let d = Draw { w, r, mode, lit, cues: status, cue_names: &cue_names, fine, text: sizes };
                    let (outcome, resp) = play::draw(ui, rect, &d, &mut self.held);
                    if !self.edit && self.held == Some(w.id) {
                        self.held_seen = true;
                    }
                    if self.edit {
                        self.edit_widget(ui, panel, w, rect, size, acts);
                    } else {
                        self.waiting_overlay(ui, &p, rect, w, r, env.learn);
                        self.widget_menu(&resp, panel, w, r, g, learn_allowed, acts);
                        self.outcome(outcome, panel, w, r, acts);
                    }
                }
                if self.edit
                    && let Some(i) = self.interaction
                {
                    let ok = grid::can_place(&panel.widgets, Some(i.widget), i.cell, i.span, panel.columns);
                    let ghost = cell_rect(origin, i.cell, i.span, size);
                    let color = if ok { theme::OK } else { theme::ERROR };
                    p.rect_filled(ghost, theme::RADIUS, color.gamma_multiply(0.18));
                    p.rect_stroke(ghost, theme::RADIUS, Stroke::new(theme::STROKE_STRONG, color), StrokeKind::Inside);
                }
            });
        });
        if fading.is_some() || self.triggers.learning.is_some() || env.learn.is_waiting() {
            ui.ctx().request_repaint();
        }
    }

    /// Turns what a widget returned into acts.
    fn outcome(&mut self, outcome: Outcome, panel: &Panel, w: &Widget, r: &Resolved, acts: &mut Vec<Act>) {
        let Some(info) = &r.param else {
            if outcome == Outcome::Fire {
                acts.push(Act::Fire(panel.id, w.id));
            }
            return;
        };
        match outcome {
            Outcome::None => {}
            Outcome::Set(v) => acts.push(Act::Set(info.node, info.param.clone(), v)),
            Outcome::Press(v) => {
                self.press_serial += 1;
                acts.push(Act::Cmd(Command::SetParam { node: info.node, param: info.param.clone(), value: v }, Some(self.button_key(w.id))));
            }
            Outcome::Release(v) => {
                acts.push(Act::Cmd(Command::SetParam { node: info.node, param: info.param.clone(), value: v }, Some(self.button_key(w.id))));
            }
            Outcome::Fire => acts.push(Act::Fire(panel.id, w.id)),
        }
    }

    /// History key that groups the press and the release of a momentary button.
    fn button_key(&self, widget: WidgetId) -> String {
        format!("panel-button:{}:{}", widget.0, self.press_serial)
    }

    /// Blinking outline of a widget waiting for a MIDI control.
    fn waiting_overlay(&self, ui: &Ui, p: &egui::Painter, rect: Rect, w: &Widget, r: &Resolved, learn: &MidiLearn) {
        let waiting = match r.param.as_ref().and_then(|i| learn_key(i).map(|k| (i.node, k))) {
            Some((node, key)) => learn.is_waiting_for(node, &key),
            None => self.triggers.learning.is_some_and(|(_, id)| id == w.id),
        };
        if waiting {
            let alpha = crate::midi_learn::blink(ui.input(|i| i.time));
            p.rect_stroke(rect, theme::RADIUS, Stroke::new(theme::STROKE_STRONG, theme::MODULATION.gamma_multiply(alpha)), StrokeKind::Inside);
            p.text(rect.center_top() + vec2(0.0, theme::CELL_PADDING), egui::Align2::CENTER_TOP, t!("midi_learn.waiting"), egui::FontId::proportional(theme::TEXT_BODY), theme::MODULATION.gamma_multiply(alpha));
        }
    }

    /// Right-click menu of a widget in play mode: "Learn MIDI" and "Forget MIDI". Without
    /// `learn_allowed` (the performance view) the menu offers neither.
    #[allow(clippy::too_many_arguments)]
    fn widget_menu(&mut self, resp: &egui::Response, panel: &Panel, w: &Widget, r: &Resolved, g: &Graph, learn_allowed: bool, acts: &mut Vec<Act>) {
        if w.kind == WidgetKind::Label || !learn_allowed {
            return;
        }
        resp.context_menu(|ui| {
            theme::menu_padding(ui);
            if midi::is_trigger_widget(w.kind) {
                if ui.button(t!("midi_learn.menu.learn")).clicked() {
                    acts.push(Act::LearnTrigger(panel.id, w.id));
                    ui.close();
                }
                if let Some(trigger) = &w.midi {
                    ui.weak(midi::describe(trigger));
                    if ui.button(t!("midi_learn.menu.forget")).clicked() {
                        let mut cleared = w.clone();
                        cleared.midi = None;
                        acts.push(Act::Cmd(Command::UpdateWidget { panel: panel.id, widget: cleared }, None));
                        ui.close();
                    }
                }
            } else if let Some(info) = &r.param {
                match learn_key(info) {
                    Some(key) => {
                        let replaces = g.node(info.node).is_some_and(|n| n.expressions.contains_key(&key));
                        if ui.button(crate::midi_learn::menu_text(replaces)).clicked() {
                            acts.push(Act::LearnParam(info.node, key.clone()));
                            ui.close();
                        }
                        let bound_to_midi = g.node(info.node).and_then(|n| n.bindings.get(&key)).is_some_and(|b| crate::midi_learn::is_midi_binding(g, b));
                        if bound_to_midi && ui.button(t!("midi_learn.menu.forget")).clicked() {
                            acts.push(Act::Cmd(Command::UnbindParam { node: info.node, param: key }, None));
                            ui.close();
                        }
                    }
                    None => {
                        ui.add_enabled(false, egui::Button::new(t!("midi_learn.menu.learn"))).on_disabled_hover_text(t!("panels.midi.unsupported"));
                    }
                }
            } else {
                ui.add_enabled(false, egui::Button::new(t!("midi_learn.menu.learn"))).on_disabled_hover_text(t!("panels.midi.no_target"));
            }
        });
    }

    /// Edit mode: select, move and resize a widget with the mouse, delete it from its menu.
    #[allow(clippy::too_many_arguments)]
    fn edit_widget(&mut self, ui: &mut Ui, panel: &Panel, w: &Widget, rect: Rect, size: Vec2, acts: &mut Vec<Act>) {
        let pitch = [size.x + GAP, size.y + GAP];
        let id = Id::unique(("panel-edit", w.id.0));
        let body = ui.interact(rect, id, Sense::click_and_drag());
        let handle_rect = Rect::from_min_size(rect.right_bottom() - vec2(HANDLE, HANDLE), vec2(HANDLE, HANDLE));
        let handle = ui.interact(handle_rect, id.with("resize"), Sense::drag());
        // The selection replaces the outline of the cell (drawn over it), it does not add a second one.
        if self.selected_widget == Some(w.id) {
            ui.painter().rect_stroke(rect, theme::RADIUS, Stroke::new(theme::STROKE_STRONG, theme::ACCENT), StrokeKind::Inside);
        }
        let grip = ui.painter_at(handle_rect);
        grip.rect_filled(handle_rect.shrink(theme::SPACE_XS), theme::RADIUS_SMALL, play::ACCENT.gamma_multiply(if handle.hovered() || handle.dragged() { 1.0 } else { 0.6 }));
        if body.clicked() || body.drag_started() || handle.drag_started() {
            self.selected_widget = Some(w.id);
        }
        // Move.
        if body.drag_started() && !handle.dragged() {
            self.interaction = Some(Edit { widget: w.id, resize: false, cell: w.cell, span: w.span });
        }
        if body.dragged()
            && let Some(i) = &mut self.interaction
            && i.widget == w.id
            && !i.resize
        {
            let moved = grid::cells_moved(body.total_drag_delta().map_or([0.0, 0.0], |d| [d.x, d.y]), pitch);
            i.cell = grid::moved_cell(w.cell, moved, w.span, panel.columns);
        }
        if body.drag_stopped()
            && let Some(i) = self.interaction.take_if(|i| i.widget == w.id && !i.resize)
            && i.cell != w.cell
            && grid::can_place(&panel.widgets, Some(w.id), i.cell, w.span, panel.columns)
        {
            acts.push(Act::Cmd(Command::MoveWidget { panel: panel.id, id: w.id, cell: i.cell }, None));
        }
        // Resize.
        if handle.drag_started() {
            self.interaction = Some(Edit { widget: w.id, resize: true, cell: w.cell, span: w.span });
        }
        if handle.dragged()
            && let Some(i) = &mut self.interaction
            && i.widget == w.id
            && i.resize
        {
            let moved = grid::cells_moved(handle.total_drag_delta().map_or([0.0, 0.0], |d| [d.x, d.y]), pitch);
            i.span = grid::resized_span(w.cell, w.span, moved, panel.columns);
        }
        if handle.drag_stopped()
            && let Some(i) = self.interaction.take_if(|i| i.widget == w.id && i.resize)
            && i.span != w.span
            && grid::can_place(&panel.widgets, Some(w.id), w.cell, i.span, panel.columns)
        {
            let mut resized = w.clone();
            resized.span = i.span;
            acts.push(Act::Cmd(Command::UpdateWidget { panel: panel.id, widget: resized }, None));
        }
        if body.hovered() || handle.hovered() {
            ui.ctx().set_cursor_icon(if handle.hovered() || handle.dragged() { egui::CursorIcon::ResizeNwSe } else { egui::CursorIcon::Grab });
        }
        body.context_menu(|ui| {
            theme::menu_padding(ui);
            if ui.button(t!("panels.widget.delete")).clicked() {
                acts.push(Act::Cmd(Command::RemoveWidget { panel: panel.id, id: w.id }, None));
                ui.close();
            }
        });
    }

    // --- Edit mode: properties ---------------------------------------------------------------

    fn properties(&mut self, ui: &mut Ui, env: &mut Env, panel: &Panel, w: &Widget, acts: &mut Vec<Act>) {
        let g = env.history.graph();
        let r = play::resolve(g, Some(env.engine), w);
        let key = format!("panel-edit:{}:{}", w.id.0, env.gesture);
        let mut edited = w.clone();
        ui.horizontal(|ui| {
            ui.label(RichText::new(kind_name(w.kind)).strong());
            if let Some(info) = &r.param {
                ui.weak(&info.title);
            } else if let Some(name) = &r.preset {
                ui.weak(name);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::icon_button(ui, egui_phosphor::regular::TRASH, &t!("panels.widget.delete")).clicked() {
                    acts.push(Act::Cmd(Command::RemoveWidget { panel: panel.id, id: w.id }, None));
                    self.selected_widget = None;
                }
            });
        });
        egui::Grid::new("panel-properties").num_columns(2).spacing([theme::SPACE_M, theme::SPACE_S]).show(ui, |ui| {
            ui.label(t!("panels.props.label"));
            ui.add(egui::TextEdit::singleline(&mut edited.label).hint_text(play::caption(&Widget { label: String::new(), ..w.clone() }, &r)).desired_width(220.0));
            ui.end_row();

            ui.label(t!("panels.props.color"));
            ui.horizontal(|ui| {
                let mut c = w.color.unwrap_or_else(|| {
                    let a = play::ACCENT;
                    [a.r(), a.g(), a.b(), 255]
                });
                if ui.color_edit_button_srgba_unmultiplied(&mut c).changed() {
                    edited.color = Some(c);
                }
                if w.color.is_some() && ui.small_button(t!("panels.props.color_reset")).clicked() {
                    edited.color = None;
                }
            });
            ui.end_row();

            if let Some(info) = &r.param {
                ui.label(t!("panels.props.range"));
                let (min, max) = info.range;
                ui.label(format!("[{}, {}]", theme::format_value(min), theme::format_value(max))).on_hover_text(t!("panels.props.range_tooltip"));
                ui.end_row();
                // Another type for the same setting.
                let mut options: Vec<WidgetKind> = Vec::new();
                for (kind, _) in values::options(info.kind, false) {
                    if drives_scalar(kind) && !options.contains(&kind) {
                        options.push(kind);
                    }
                }
                if drives_scalar(w.kind) && options.len() > 1 {
                    ui.label(t!("panels.props.type"));
                    egui::ComboBox::from_id_salt("panel-widget-kind").selected_text(kind_name(w.kind)).show_ui(ui, |ui| {
                        for kind in &options {
                            if ui.selectable_label(*kind == w.kind, kind_name(*kind)).clicked() && *kind != w.kind {
                                edited.kind = *kind;
                                edited.span = grid::default_span(*kind, panel.columns);
                            }
                        }
                    });
                    ui.end_row();
                }
            }

            if midi::is_trigger_widget(w.kind) {
                ui.label(t!("panels.props.midi"));
                ui.horizontal(|ui| {
                    match &w.midi {
                        Some(t) => ui.label(midi::describe(t)),
                        None => ui.weak(t!("panels.props.midi_none")),
                    };
                    let waiting = self.triggers.learning == Some((panel.id, w.id));
                    if ui.selectable_label(waiting, t!("midi_learn.menu.learn")).clicked() {
                        if waiting {
                            self.triggers.cancel_learning();
                        } else {
                            acts.push(Act::LearnTrigger(panel.id, w.id));
                        }
                    }
                    if w.midi.is_some() && ui.small_button(t!("midi_learn.menu.forget")).clicked() {
                        edited.midi = None::<MidiTrigger>;
                    }
                });
                ui.end_row();
            }
        });
        if edited != *w {
            // A kind change that no longer fits its place is refused (nothing changes).
            if grid::can_place(&panel.widgets, Some(w.id), edited.cell, edited.span, panel.columns) {
                acts.push(Act::Cmd(Command::UpdateWidget { panel: panel.id, widget: edited }, Some(key)));
            }
        }
    }
}

/// True for the types that drive one number (they can swap between each other).
fn drives_scalar(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::Fader | WidgetKind::FaderHorizontal | WidgetKind::Knob | WidgetKind::Button | WidgetKind::Toggle)
}

/// Width of the grid for cells `width` points wide.
fn grid_width(width: f32, columns: u32) -> f32 {
    columns as f32 * (width + GAP) - GAP
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{ParamValue, PresetId};

    fn add_node(h: &mut History, kind: &str) -> NodeId {
        h.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap()
    }

    #[test]
    fn a_new_widget_takes_the_first_free_place() {
        let mut panel = Panel::new("P", 4);
        let a = new_widget(&panel, WidgetKind::Fader, None, String::new());
        assert_eq!((a.cell, a.span), ([0, 0], [1, 3]));
        let mut a = a;
        a.id = WidgetId(1);
        panel.widgets.push(a);
        let b = new_widget(&panel, WidgetKind::Knob, None, String::new());
        assert_eq!(b.cell, [1, 0], "beside the fader");
        panel.widgets.push(Widget { id: WidgetId(2), ..b });
        let c = new_widget(&panel, WidgetKind::Xy, None, String::new());
        assert_eq!(c.cell, [1, 2], "under the knob, beside the fader");
        assert!(grid::can_place(&panel.widgets, None, c.cell, c.span, panel.columns));
    }

    #[test]
    fn a_trigger_learning_is_dropped_while_the_view_locks_the_learn() {
        let mut h = History::new(Graph::new());
        let mut window = PanelsWindow::default();
        let mut cues = CuePanel::default();
        window.triggers.learning = Some((PanelId(1), WidgetId(1)));
        let ctx = Context::default();
        window.frame(&ctx, &mut h, &mut cues, false, true);
        assert!(window.triggers.learning.is_some(), "kept while the learn is allowed");
        window.frame(&ctx, &mut h, &mut cues, false, false);
        assert!(window.triggers.learning.is_none(), "dropped once the view locks the learn");
        window.triggers.learning = Some((PanelId(1), WidgetId(1)));
        window.stop_editing();
        assert!(window.triggers.learning.is_none(), "entering the view cancels it");
    }

    #[test]
    fn a_held_button_whose_panel_is_left_is_released() {
        let mut h = History::new(Graph::new());
        let n = add_node(&mut h, "channels.counter");
        let mut w = Widget::new(WidgetKind::Button, [0, 0]);
        w.target = Some(WidgetTarget::Param { node: n, param: "modulo".into(), component: None });
        h.apply(Command::AddPanel { panel: Panel::new("P", 4) }).unwrap();
        h.apply(Command::AddWidget { panel: PanelId(1), widget: w }).unwrap();
        let id = h.graph().panel(PanelId(1)).unwrap().widgets[0].id;
        h.apply(Command::SetParam { node: n, param: "modulo".into(), value: projekt_graph::ParamValue::Int(1) }).unwrap();

        let mut window = PanelsWindow::default();
        let mut cues = CuePanel::default();
        let ctx = Context::default();
        window.held = Some(id);
        window.held_seen = true;
        window.frame(&ctx, &mut h, &mut cues, false, true);
        assert_eq!(window.held, Some(id), "still drawn: still held");
        window.frame(&ctx, &mut h, &mut cues, false, true);
        assert_eq!(window.held, None, "no longer drawn: released");
        assert_eq!(h.graph().node(n).unwrap().params["modulo"], projekt_graph::ParamValue::Int(0), "the release is sent");
        window.held = Some(id);
        window.reset();
        assert_eq!(window.held, None, "a reset forgets it");
    }

    #[test]
    fn adding_a_setting_creates_a_valid_widget_of_the_right_type() {
        let mut h = History::new(Graph::new());
        let n = add_node(&mut h, "channels.counter");
        let panel = Panel::new("P", 8);
        let w = param_widget(h.graph(), &panel, n, "modulo", values::default_option(ParamKind::Int, false).unwrap().0, None).unwrap();
        assert_eq!(w.kind, WidgetKind::Fader);
        assert!(matches!(&w.target, Some(WidgetTarget::Param { node, param, component: None }) if *node == n && param == "modulo"));
        assert!(!w.label.is_empty());
        assert!(param_widget(h.graph(), &panel, n, "nope", WidgetKind::Fader, None).is_none());
    }

    #[test]
    fn adding_without_a_panel_creates_one_and_it_is_one_undo() {
        let mut h = History::new(Graph::new());
        let n = add_node(&mut h, "channels.counter");
        let w = param_widget(h.graph(), &Panel::new("", 8), n, "modulo", WidgetKind::Fader, None).unwrap();
        let cmd = add_command(h.graph(), None, w.clone());
        sync::apply(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().panels().len(), 1);
        assert_eq!(h.graph().panels()[0].widgets.len(), 1);
        let panel = h.graph().panels()[0].id;
        // A second one goes into the same panel, beside the first.
        let w2 = param_widget(h.graph(), h.graph().panel(panel).unwrap(), n, "modulo", WidgetKind::Fader, None).unwrap();
        let cmd = add_command(h.graph(), Some(panel), w2);
        sync::apply(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().panels()[0].widgets.len(), 2);
        assert_ne!(h.graph().panels()[0].widgets[0].cell, h.graph().panels()[0].widgets[1].cell);
        h.undo().unwrap();
        assert_eq!(h.graph().panels()[0].widgets.len(), 1);
        h.undo().unwrap();
        assert!(h.graph().panels().is_empty());
    }

    /// The edit of a fader gesture: successive values of the same gesture are one undo step.
    #[test]
    fn playing_a_fader_is_one_undo_per_gesture() {
        let mut h = History::new(Graph::new());
        let n = add_node(&mut h, "channels.counter");
        let before = h.graph().node(n).unwrap().params.get("modulo").cloned();
        for v in [1, 2, 3, 4] {
            sync::set(&mut h, n, "modulo", ParamValue::Int(v), 7).unwrap();
        }
        assert_eq!(h.graph().node(n).unwrap().params["modulo"], ParamValue::Int(4));
        h.undo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().params.get("modulo").cloned(), before, "the whole gesture is undone at once");
    }

    #[test]
    fn a_pad_recalls_a_preset_and_lights_during_the_fade() {
        let mut h = History::new(Graph::new());
        let n = add_node(&mut h, "channels.counter");
        h.apply(Command::SetParam { node: n, param: "modulo".into(), value: ParamValue::Int(8) }).unwrap();
        h.apply(Command::CapturePreset { name: "A".into(), nodes: vec![n] }).unwrap();
        h.apply(Command::SetParam { node: n, param: "modulo".into(), value: ParamValue::Int(2) }).unwrap();
        let mut pad = Widget::new(WidgetKind::PresetPad, [0, 0]);
        pad.target = Some(WidgetTarget::Preset { preset: PresetId(1) });
        let mut go = Widget::new(WidgetKind::CueGo, [1, 0]);
        go.span = [1, 1];
        h.apply(Command::AddPanel { panel: Panel::new("P", 4) }).unwrap();
        h.apply(Command::AddWidget { panel: PanelId(1), widget: pad }).unwrap();
        h.apply(Command::AddWidget { panel: PanelId(1), widget: go }).unwrap();
        h.apply(Command::SetCues { cues: vec![projekt_graph::Cue::new(PresetId(1), 2.0, projekt_graph::FadeCurve::Linear)] }).unwrap();

        let mut window = PanelsWindow::default();
        let mut cues = CuePanel::default();
        window.fire(&mut h, &mut cues, PanelId(1), WidgetId(1)).unwrap();
        assert_eq!(h.graph().node(n).unwrap().params["modulo"], ParamValue::Int(8), "the preset is recalled");
        assert_eq!(cues.player.fading_preset(), Some(PresetId(1)), "its pad lights up");
        assert!(cues.player.fading(), "with the fade of its cue");
        h.undo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().params["modulo"], ParamValue::Int(2), "one undo step");

        // GO plays the next cue of the list.
        assert_eq!(cues.player.current(), None);
        window.fire(&mut h, &mut cues, PanelId(1), WidgetId(2)).unwrap();
        assert_eq!(cues.player.current(), Some(0));
        // Firing a widget that no longer exists does nothing.
        window.fire(&mut h, &mut cues, PanelId(1), WidgetId(99)).unwrap();
    }

    #[test]
    fn a_pad_whose_preset_is_gone_reports_an_error_instead_of_crashing() {
        let mut h = History::new(Graph::new());
        let mut pad = Widget::new(WidgetKind::PresetPad, [0, 0]);
        pad.target = Some(WidgetTarget::Preset { preset: PresetId(5) });
        h.apply(Command::AddPanel { panel: Panel::new("P", 4) }).unwrap();
        h.apply(Command::AddWidget { panel: PanelId(1), widget: pad }).unwrap();
        let mut window = PanelsWindow::default();
        let mut cues = CuePanel::default();
        assert!(window.fire(&mut h, &mut cues, PanelId(1), WidgetId(1)).is_err());
        assert_eq!(cues.player.fading_preset(), None);
    }

    #[test]
    fn the_cells_fill_the_width_with_equal_gutters() {
        assert!((cell_width(8.0 * 50.0 + 7.0 * GAP, 8) - 50.0).abs() < 1e-3);
        assert!((grid_width(cell_width(1000.0, 8), 8) - 1000.0).abs() < 1e-3, "no empty column on the right");
        assert_eq!(cell_width(10.0, 8), CELL_MIN);
        assert_eq!(row_height(10_000.0), CELL_MAX);
        let r = cell_rect(pos2(0.0, 0.0), [1, 2], [2, 1], vec2(50.0, 40.0));
        assert_eq!((r.min, r.size()), (pos2(50.0 + GAP, 2.0 * (40.0 + GAP)), vec2(100.0 + GAP, 40.0)));
        assert_eq!(GAP, theme::GUTTER);
    }

    #[test]
    fn a_fitted_panel_holds_whole_in_its_area() {
        // The live set of the performance view: a title on row 0, then 6 rows of widgets, on 8
        // columns, in the panels area of a 1600x900 window.
        let mut widgets = Vec::new();
        let mut add = |kind, cell: [u32; 2], span: [u32; 2]| {
            let mut w = Widget::new(kind, cell);
            w.span = span;
            widgets.push(w);
        };
        add(WidgetKind::Label, [0, 0], [8, 1]);
        add(WidgetKind::Fader, [0, 1], [1, 3]);
        add(WidgetKind::Xy, [3, 1], [3, 3]);
        add(WidgetKind::FaderHorizontal, [0, 4], [6, 1]);
        add(WidgetKind::PresetPad, [0, 5], [2, 2]);
        add(WidgetKind::CueGo, [7, 5], [1, 2]);
        let rows = grid::rows_used(&widgets);
        assert_eq!(rows, 7);
        let text = text_rows(&widgets, rows);
        assert_eq!(text, vec![true, false, false, false, false, false, false], "only the title row is text");
        let (width, height) = (970.0, 790.0);
        let size = fit_cell_size(width, height, 8, &text);
        let tops = row_tops(&text, size.y);
        assert!((grid_width(size.x, 8) - width).abs() < 1e-3, "fills the width");
        assert!(tops[rows as usize] - GAP <= height + 1e-3, "fits the height: {tops:?}");
        assert!(size.y >= 100.0 && size.y <= size.x, "the cells stay big, never taller than wide: {size:?}");
        let title = span_rect(pos2(0.0, 0.0), [0, 0], [8, 1], size, &tops);
        assert_eq!(title.height(), TEXT_ROW, "the title takes one line, not a cell");
        let pad = span_rect(pos2(0.0, 0.0), [0, 5], [2, 2], size, &tops);
        assert!(pad.max.y <= height + 1e-3 && (pad.height() - (2.0 * size.y + GAP)).abs() < 1e-3);
        // A wide, low area: the height decides the rows; without text rows the rows are uniform.
        let low = fit_cell_size(2000.0, 400.0, 8, &[false; 4]);
        assert!((4.0 * (low.y + GAP) - GAP - 400.0).abs() < 1e-3);
        assert_eq!(row_tops(&[false; 2], 50.0), vec![0.0, 50.0 + GAP, 2.0 * (50.0 + GAP)]);
        let square = vec2(50.0, 50.0);
        assert_eq!(span_rect(pos2(0.0, 0.0), [1, 2], [2, 1], square, &row_tops(&[false; 3], 50.0)), cell_rect(pos2(0.0, 0.0), [1, 2], [2, 1], square));
        let tall = fit_cell_size(400.0, 10_000.0, 4, &[false]);
        assert_eq!(tall.y, tall.x, "a high area does not stretch the cells");
        assert_eq!(fit_cell_size(10.0, 10.0, 8, &[false; 9]), vec2(CELL_MIN, CELL_MIN));
    }

    #[test]
    fn only_scalar_settings_can_learn_a_control() {
        let info = |kind, component| play::ParamInfo {
            node: NodeId(1),
            param: "c".into(),
            component,
            kind,
            range: (0.0, 1.0),
            value: ParamValue::Float(0.0),
            shown: ParamValue::Float(0.0),
            bound: false,
            expression: false,
            title: String::new(),
        };
        assert_eq!(learn_key(&info(ParamKind::Float, None)).as_deref(), Some("c"));
        assert_eq!(learn_key(&info(ParamKind::Color, Some(1))).as_deref(), Some("c.g"));
        assert_eq!(learn_key(&info(ParamKind::Vec2, None)), None);
        assert_eq!(learn_key(&info(ParamKind::Bool, None)), None);
    }

}
