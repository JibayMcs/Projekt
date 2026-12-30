//! Code windows: the code editor of the code nodes (WGSL, GLSL and Rhai), one window per node.
//!
//! A window is docked in the graph editor area by default, at about 60% of its size. Its title
//! bar holds the buttons to detach it (an operating system window, a viewport, which can go on
//! another screen), to re-dock it and to close it. Closing a detached window with its own close
//! button re-docks it: the code stays open. A docked window is moved by dragging that title bar.
//! The text goes to the graph through a [`CodeBuffer`], one per window, as the former inline
//! editor did.
//!
//! Pending typing is also committed as soon as the editor loses the keyboard focus, and before
//! nodes are deleted: a deleted node can no longer receive it.

use std::time::{Duration, Instant};

use egui::{Color32, Context, CursorIcon, Id, Pos2, Rect, Response, ScrollArea, Sense, Ui, Vec2, ViewportBuilder, ViewportCommand, ViewportId, pos2, vec2};
use projekt_engine::Engine;
use projekt_graph::{History, NodeId, registry};

use crate::code::CodeBuffer;
use crate::code_editor::{self, CodeEditor, Language};
use crate::theme;

/// Share of the graph editor area taken by a docked window when it opens.
const DOCKED_SHARE: f32 = 0.6;
/// Smallest height of the editor, whatever the size of the window (points).
const EDITOR_MIN_HEIGHT: f32 = theme::CODE_EDITOR_MIN_HEIGHT;
/// Height of the list of compile errors under the editor (points).
const DIAGNOSTICS_HEIGHT: f32 = theme::CODE_DIAGNOSTICS_HEIGHT;
/// Height of the status line under the editor (points): one control and the gap above it.
const STATUS_HEIGHT: f32 = theme::CONTROL_HEIGHT + theme::SPACE_S;
/// Size of a window when it is detached (points).
const DETACHED_SIZE: [f32; 2] = [900.0, 640.0];
/// Color of the compiled status (the error one is [`theme::ERROR_TEXT`]).
const COMPILED_TEXT: Color32 = theme::OK;

/// Language of the code of a node, for the nodes whose `code` parameter is edited in a code
/// window: `None` for the other nodes.
pub fn language_of(kind: &str) -> Option<Language> {
    let def = registry().get(kind)?;
    def.params.iter().any(|p| p.id == "code").then_some(match kind {
        "texture.compute" => Language::WgslCompute,
        "geometry.particle_force" => Language::WgslForce,
        "texture.glsl" => Language::Glsl,
        "channels.script" => Language::Rhai,
        _ => Language::Wgsl,
    })
}

/// Name of a language, as shown in the title (a proper name, not translated).
fn language_name(language: Language) -> &'static str {
    match language {
        Language::Wgsl | Language::WgslCompute | Language::WgslForce => "WGSL",
        Language::Glsl => "GLSL",
        Language::Rhai => "Rhai",
    }
}

/// Short description of what the code of a language receives, shown on the title's tooltip.
pub fn language_hint(language: Language) -> String {
    match language {
        Language::Wgsl => projekt_i18n::t!("panel.code.wgsl.hint"),
        Language::WgslCompute => projekt_i18n::t!("panel.code.compute.hint"),
        Language::WgslForce => projekt_i18n::t!("panel.code.force.hint"),
        Language::Glsl => projekt_i18n::t!("panel.code.glsl.hint"),
        Language::Rhai => projekt_i18n::t!("panel.code.rhai.hint"),
    }
}

/// Status shown for a node in error: a script also fails while it runs, not only to compile.
pub fn error_status(language: Language) -> String {
    match language {
        Language::Wgsl | Language::WgslCompute | Language::WgslForce | Language::Glsl => projekt_i18n::t!("panel.code.error"),
        Language::Rhai => projekt_i18n::t!("panel.code.script_error"),
    }
}

/// Title of the window of a node: its name and its language.
fn title_of(history: &History, node: NodeId, language: Language) -> String {
    let name = history.graph().node(node).map(|n| n.name.clone()).unwrap_or_default();
    projekt_i18n::t!("window.code.title", name = name, language = language_name(language))
}

/// Identity of the window of a node (its position and size are remembered under it).
fn window_id(node: NodeId) -> Id {
    Id::unique(("code-window", node.0))
}

/// Identity of the OS window of a detached node.
fn viewport_id(node: NodeId) -> ViewportId {
    ViewportId::from_hash_of(("code-window", node.0))
}

/// Position of a window dragged by its header: where it was when the drag started, moved by the
/// whole movement of the pointer since, kept inside `area` (a window larger than the area sticks
/// to its top left corner).
fn dragged_position(origin: Pos2, movement: Vec2, size: Vec2, area: Rect) -> Pos2 {
    let p = origin + movement;
    pos2(p.x.min(area.max.x - size.x).max(area.min.x), p.y.min(area.max.y - size.y).max(area.min.y))
}

/// Drag of a docked window by its header.
#[derive(Default)]
struct HeaderDrag {
    /// Top left corner of the window when the drag started.
    origin: Option<Pos2>,
    /// Position to give to the window on the next frame.
    target: Option<Pos2>,
}

impl HeaderDrag {
    /// Follows the header of the window occupying `window` inside `area`.
    fn follow(&mut self, header: &Response, window: Rect, area: Rect) {
        if !header.dragged() {
            self.origin = None;
            return;
        }
        let origin = *self.origin.get_or_insert(window.min);
        let movement = header.total_drag_delta().unwrap_or_default();
        self.target = Some(dragged_position(origin, movement, window.size(), area));
        header.ctx.request_repaint();
    }
}

/// Header of a code window: name, language and buttons. When docked, the row itself senses the
/// drags that move the window (the buttons, drawn above it, keep their clicks). Returns what the
/// buttons asked for, and the response of the row.
fn header(ui: &mut Ui, title: &str, hint: &str, detached: bool) -> (Step, Response) {
    let mut step = Step::Keep;
    let sense = if detached { Sense::hover() } else { Sense::drag() };
    // The title bar of every window (band, heading-size title, close cross), with the button
    // that detaches or docks the window left of the cross.
    let (closed, mut response) = theme::window_title_bar(ui, title, hint, &projekt_i18n::t!("window.code.close"), sense, |ui| {
        ui.visuals_mut().button_frame = false;
        if detached {
            if theme::icon_button(ui, egui_phosphor::regular::ARROW_SQUARE_IN, &projekt_i18n::t!("window.code.dock")).clicked() {
                step = Step::Dock;
            }
        } else if theme::icon_button(ui, egui_phosphor::regular::ARROW_SQUARE_OUT, &projekt_i18n::t!("window.code.detach")).clicked() {
            step = Step::Detach;
        }
    });
    if closed {
        step = Step::Close;
    }
    if !detached {
        if response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else {
            response = response.on_hover_cursor(CursorIcon::Grab);
        }
    }
    (step, response)
}

/// One code window per node: docked in the graph editor, or detached.
#[derive(Default)]
pub struct CodeWindows {
    /// Last entry is on top among the docked windows.
    windows: Vec<CodeWindow>,
    /// A code editor had the keyboard focus during the last frame: the graph shortcuts stay off.
    typing: bool,
}

struct CodeWindow {
    node: NodeId,
    language: Language,
    detached: bool,
    editor: CodeEditor,
    buffer: CodeBuffer,
    drag: HeaderDrag,
}

/// What the user asked for a window, with its buttons or with the close button of its OS window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Keep,
    Detach,
    Dock,
    Close,
}

impl CodeWindows {
    /// Opens the code window of `node` (a node without code opens nothing), or brings the one
    /// already open to the front.
    pub fn open(&mut self, ctx: &Context, history: &History, node: NodeId) {
        let Some(language) = history.graph().node(node).and_then(|n| language_of(&n.kind)) else {
            return;
        };
        match self.windows.iter().position(|w| w.node == node) {
            Some(i) => {
                let w = self.windows.remove(i);
                if w.detached {
                    ctx.send_viewport_cmd_to(viewport_id(node), ViewportCommand::Focus);
                }
                self.windows.push(w);
            }
            None => self.windows.push(CodeWindow {
                node,
                language,
                detached: false,
                editor: CodeEditor::default(),
                buffer: CodeBuffer::default(),
                drag: HeaderDrag::default(),
            }),
        }
    }

    /// True if a code editor had the keyboard focus during the last frame: the keys belong to
    /// the code, not to the graph.
    pub fn typing(&self) -> bool {
        self.typing
    }

    /// Closes every window, committing their pending typing to `history` first. Returns the
    /// errors of the commits.
    pub fn clear(&mut self, history: &mut History, now: Instant) -> Vec<String> {
        let errors = self.flush(history, now, true);
        self.windows.clear();
        self.typing = false;
        errors
    }

    /// Drops every window without committing anything: for a document that replaced the previous
    /// one, whose windows were cleared (and committed) before the replacement, see [`Self::clear`].
    pub fn forget(&mut self) {
        self.windows.clear();
        self.typing = false;
    }

    /// Commits the pending typing of the windows to the graph (only the ones whose delay has
    /// elapsed, unless `force`). Returns the errors of the commits.
    pub fn flush(&mut self, history: &mut History, now: Instant, force: bool) -> Vec<String> {
        self.windows.iter_mut().filter_map(|w| w.buffer.send(history, now, force)).collect()
    }

    /// Time before the next pending typing is committed, to schedule the next repaint.
    pub fn remains(&self, now: Instant) -> Option<Duration> {
        self.windows.iter().filter_map(|w| w.buffer.remains(now)).min()
    }

    /// Shows the windows: the docked ones inside `area` (the graph editor, `None` when it is not
    /// displayed: they stay hidden), the detached ones as OS windows. Returns the errors of the
    /// commits made when windows close.
    pub fn show(&mut self, ctx: &Context, history: &mut History, engine: &Engine, area: Option<Rect>, now: Instant) -> Vec<String> {
        // The window of a deleted node closes with it.
        self.windows.retain(|w| history.graph().node(w.node).is_some());
        let mut typing = false;
        let mut errors = vec![];

        let mut steps = Vec::new();
        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape)) && ctx.memory(|m| m.focused().is_none()) && !ctx.any_popup_open();
        if let Some(area) = area {
            for (i, w) in self.windows.iter_mut().enumerate().filter(|(_, w)| !w.detached) {
                let node = w.node;
                let title = title_of(history, node, w.language);
                // Each new window starts a little lower and further right than the previous one.
                let cascade = vec2(theme::SPACE_2XL, theme::SPACE_2XL);
                let offset = cascade * (i % 6) as f32;
                let size = (area.size() * DOCKED_SHARE).max(theme::CODE_WINDOW_MIN_SIZE).min(area.size() - cascade - offset);
                let rect = Rect::from_min_size(area.min + cascade + offset, size);
                let mut step = Step::Keep;
                let mut focused = false;
                let mut grip = None;
                let mut window = egui::Window::new(title.clone())
                    .id(window_id(node))
                    .frame(theme::frame_window())
                    .title_bar(false)
                    .resizable(true)
                    .collapsible(false)
                    .default_rect(rect)
                    .constrain_to(area);
                if let Some(position) = w.drag.target.take() {
                    window = window.current_pos(position);
                }
                let shown = window.show(ctx, |ui| {
                    let (asked, has_focus, row) = contents(w, ui, history, engine, now, &title, false);
                    (step, focused, grip) = (asked, has_focus, Some(row));
                });
                if let (Some(shown), Some(grip)) = (shown, grip) {
                    w.drag.follow(&grip, shown.response.rect, area);
                    // Escape closes the window on top, as every window (not while typing: the
                    // editor keeps Escape for its completion and find bar).
                    if escape && ctx.top_layer_id() == Some(shown.response.layer_id) {
                        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                        step = Step::Close;
                    }
                }
                if !focused {
                    errors.extend(w.buffer.send(history, now, true));
                }
                typing |= focused;
                if step != Step::Keep {
                    steps.push((node, step));
                }
            }
        }
        errors.extend(self.apply(ctx, history, now, steps));

        let mut steps = Vec::new();
        for w in self.windows.iter_mut().filter(|w| w.detached) {
            let node = w.node;
            let title = title_of(history, node, w.language);
            let builder = crate::icon::apply(ViewportBuilder::default().with_title(title.clone()).with_inner_size(DETACHED_SIZE));
            let mut step = Step::Keep;
            ctx.show_viewport_immediate(viewport_id(node), builder, |ui, _class| {
                if ui.ctx().input(|i| i.viewport().close_requested()) {
                    // The close button of the OS window re-docks the window instead of losing it.
                    ui.ctx().send_viewport_cmd(ViewportCommand::CancelClose);
                    step = Step::Dock;
                }
                let (asked, focused, _) = egui::CentralPanel::default().show(ui, |ui| contents(w, ui, history, engine, now, &title, true)).inner;
                if step == Step::Keep {
                    step = asked;
                }
                typing |= focused;
                if !focused {
                    errors.extend(w.buffer.send(history, now, true));
                }
            });
            if step != Step::Keep {
                steps.push((node, step));
            }
        }
        errors.extend(self.apply(ctx, history, now, steps));

        self.typing = typing;
        errors
    }

    /// Applies what the windows asked for. A window that closes commits its pending typing to
    /// `history` first. Returns the errors of the commits.
    fn apply(&mut self, ctx: &Context, history: &mut History, now: Instant, steps: Vec<(NodeId, Step)>) -> Vec<String> {
        let mut errors = vec![];
        for (node, step) in steps {
            match step {
                Step::Keep => {}
                Step::Detach => {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.node == node) {
                        w.detached = true;
                    }
                }
                Step::Dock => {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.node == node) {
                        w.detached = false;
                    }
                    // The OS window is no longer shown: egui closes it at the end of the frame.
                    ctx.send_viewport_cmd_to(viewport_id(node), ViewportCommand::Close);
                }
                Step::Close => {
                    // Committed before the window goes: the keystrokes of the last moments count.
                    if let Some(i) = self.windows.iter().position(|w| w.node == node) {
                        let mut w = self.windows.remove(i);
                        errors.extend(w.buffer.send(history, now, true));
                    }
                    ctx.send_viewport_cmd_to(viewport_id(node), ViewportCommand::Close);
                }
            }
        }
        errors
    }
}

#[cfg(test)]
impl CodeWindows {
    /// Test helper: `code` typed in the open window of `node`, not sent yet.
    pub(crate) fn type_pending(&mut self, history: &mut History, node: NodeId, code: &str) {
        let now = Instant::now();
        let w = self.windows.iter_mut().find(|w| w.node == node).expect("open window");
        w.buffer.sync(history, node, now);
        w.buffer.text = code.into();
        w.buffer.modified(now);
    }
}

/// Contents of a code window: the title bar (name, language and buttons), the editor filling the
/// window, the compile status and the list of errors. Returns what the buttons asked for,
/// whether the editor has the keyboard focus, and the response of the title bar.
fn contents(w: &mut CodeWindow, ui: &mut Ui, history: &mut History, engine: &Engine, now: Instant, title: &str, detached: bool) -> (Step, bool, Response) {
    let node = w.node;
    let language = w.language;
    let editor_id = window_id(node).with("editor");
    w.buffer.sync(history, node, now);
    let (step, grip) = header(ui, title, &language_hint(language), detached);

    let error = engine.error(node);
    let diagnostics = error.map(code_editor::parse_diagnostics).unwrap_or_default();
    // The editor takes what the status line and the list of errors leave.
    let reserved = STATUS_HEIGHT + if error.is_some() { DIAGNOSTICS_HEIGHT } else { 0.0 };
    let height = (ui.available_height() - reserved).max(EDITOR_MIN_HEIGHT);
    let options = code_editor::Options { id: editor_id, language, diagnostics: &diagnostics, min_height: height };
    // Long lines wrap inside the editor (never cut by its right edge): the text scrolls vertically.
    let changed = ScrollArea::vertical()
        .id_salt("code")
        .auto_shrink([false, false])
        .min_scrolled_height(height)
        .max_height(height)
        .show(ui, |ui| w.editor.show(ui, &mut w.buffer.text, &options))
        .inner;
    if changed {
        w.buffer.modified(now);
    }

    ui.horizontal(|ui| {
        if w.buffer.pending() {
            ui.weak(projekt_i18n::t!("panel.code.pending"));
        }
        match error {
            Some(_) => ui.colored_label(theme::ERROR_TEXT, error_status(language)),
            None => ui.colored_label(COMPILED_TEXT, projekt_i18n::t!("panel.code.compiled")),
        };
    });
    if error.is_some() {
        ScrollArea::vertical().id_salt("errors").auto_shrink([false, true]).max_height(DIAGNOSTICS_HEIGHT).show(ui, |ui| {
            w.editor.show_diagnostics(ui, &w.buffer.text, &diagnostics, editor_id);
        });
    }

    let focused = ui.memory(|m| m.has_focus(editor_id));
    (step, focused, grip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::apply;
    use projekt_graph::{Command, Graph, ParamValue};

    #[test]
    fn code_nodes_are_the_ones_with_a_code_parameter() {
        assert_eq!(language_of("texture.shader"), Some(Language::Wgsl));
        assert_eq!(language_of("texture.compute"), Some(Language::WgslCompute));
        assert_eq!(language_of("geometry.particle_force"), Some(Language::WgslForce));
        assert_eq!(language_of("texture.glsl"), Some(Language::Glsl));
        assert_eq!(language_of("geometry.shader_material"), Some(Language::Wgsl));
        assert_eq!(language_of("channels.script"), Some(Language::Rhai));
        assert_eq!(language_of("texture.blur"), None);
        assert_eq!(language_of("no.such.node"), None);
    }

    fn add(h: &mut History, kind: &str) -> NodeId {
        apply(h, Command::AddNode { kind: kind.into(), position: [0.0; 2], name: None }, None).unwrap().unwrap()
    }

    fn code_of(h: &History, n: NodeId) -> String {
        match h.graph().node(n).and_then(|x| x.params.get("code")) {
            Some(ParamValue::Text(t)) => t.clone(),
            _ => String::new(),
        }
    }

    fn order(w: &CodeWindows) -> Vec<NodeId> {
        w.windows.iter().map(|w| w.node).collect()
    }

    #[test]
    fn a_dragged_window_follows_the_pointer_inside_the_area() {
        let area = Rect::from_min_max(pos2(100.0, 50.0), pos2(900.0, 650.0));
        let size = vec2(400.0, 300.0);
        let origin = pos2(200.0, 100.0);
        assert_eq!(dragged_position(origin, vec2(30.0, -20.0), size, area), pos2(230.0, 80.0));
        assert_eq!(dragged_position(origin, vec2(-999.0, -999.0), size, area), area.min);
        assert_eq!(dragged_position(origin, vec2(999.0, 999.0), size, area), pos2(500.0, 350.0));
        assert_eq!(dragged_position(origin, vec2(10.0, 10.0), vec2(2000.0, 2000.0), area), area.min);
    }

    #[test]
    fn dragging_the_header_moves_a_docked_window() {
        use egui::{Event, Modifiers, PointerButton, RawInput};
        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 800.0));
        let mut drag = HeaderDrag::default();
        let mut frame = |events: Vec<Event>| {
            let input = RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let mut rects = (Rect::NOTHING, Rect::NOTHING);
            let mut output = ctx.run_ui(input, |ui| {
                let mut window = egui::Window::new("code")
                    .title_bar(false)
                    .default_rect(Rect::from_min_size(pos2(100.0, 100.0), vec2(400.0, 300.0)))
                    .constrain_to(screen);
                if let Some(p) = drag.target.take() {
                    window = window.current_pos(p);
                }
                let mut grip = None;
                let shown = window.show(ui.ctx(), |ui| {
                    grip = Some(header(ui, "title", "hint", false).1);
                    ui.allocate_space(ui.available_size());
                });
                let (shown, grip) = (shown.unwrap(), grip.unwrap());
                rects = (shown.response.rect, grip.rect);
                drag.follow(&grip, shown.response.rect, screen);
            });
            output.textures_delta.clear();
            rects
        };
        frame(vec![]);
        let (before, grip) = frame(vec![]);
        // On the title itself, at the left end of the header.
        let start = grip.left_center() + vec2(8.0, 0.0);
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(vec![Event::PointerMoved(start)]);
        frame(vec![button(start, true)]);
        let end = start + vec2(150.0, 90.0);
        frame(vec![Event::PointerMoved(end)]);
        frame(vec![]);
        frame(vec![button(end, false)]);
        let (after, _) = frame(vec![]);
        assert!((after.min - before.min - vec2(150.0, 90.0)).length() < 1.0, "{before:?} -> {after:?}");
        assert_eq!(after.size(), before.size());
    }

    #[test]
    fn open_gives_one_window_per_node_and_brings_it_to_front() {
        let ctx = Context::default();
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.shader");
        let b = add(&mut h, "texture.shader");
        let mut w = CodeWindows::default();
        w.open(&ctx, &h, a);
        w.open(&ctx, &h, b);
        assert_eq!(order(&w), vec![a, b]);
        w.open(&ctx, &h, a);
        assert_eq!(order(&w), vec![b, a]);
    }

    #[test]
    fn open_ignores_the_nodes_without_code() {
        let ctx = Context::default();
        let mut h = History::new(Graph::new());
        let blur = add(&mut h, "texture.blur");
        let mut w = CodeWindows::default();
        w.open(&ctx, &h, blur);
        assert!(w.windows.is_empty());
    }

    #[test]
    fn detach_dock_and_close() {
        let ctx = Context::default();
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.shader");
        let mut w = CodeWindows::default();
        let t = Instant::now();
        w.open(&ctx, &h, a);
        assert!(w.apply(&ctx, &mut h, t, vec![(a, Step::Detach)]).is_empty());
        assert!(w.windows[0].detached);
        w.apply(&ctx, &mut h, t, vec![(a, Step::Keep)]);
        assert!(w.windows[0].detached);
        w.apply(&ctx, &mut h, t, vec![(a, Step::Dock)]);
        assert!(!w.windows[0].detached);
        assert!(w.apply(&ctx, &mut h, t, vec![(a, Step::Close)]).is_empty());
        assert!(w.windows.is_empty());
        // A window already closed: nothing happens.
        assert!(w.apply(&ctx, &mut h, t, vec![(a, Step::Close)]).is_empty());
    }

    #[test]
    fn closing_commits_the_pending_typing() {
        let ctx = Context::default();
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.shader");
        let before = code_of(&h, a);
        let mut w = CodeWindows::default();
        let t = Instant::now();
        w.open(&ctx, &h, a);
        let win = &mut w.windows[0];
        win.buffer.sync(&mut h, a, t);
        win.buffer.text.push_str("// typed");
        win.buffer.modified(t);
        // Less than the delay after the keystroke: the close still sends it.
        assert!(w.apply(&ctx, &mut h, t, vec![(a, Step::Close)]).is_empty());
        assert_eq!(code_of(&h, a), format!("{before}// typed"));
        assert!(w.windows.is_empty());
    }

    #[test]
    fn clear_commits_the_pending_typing_of_every_window() {
        let ctx = Context::default();
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.shader");
        let mut w = CodeWindows::default();
        let t = Instant::now();
        w.open(&ctx, &h, a);
        let win = &mut w.windows[0];
        win.buffer.sync(&mut h, a, t);
        win.buffer.text = "// cleared".into();
        win.buffer.modified(t);
        assert!(w.clear(&mut h, t).is_empty());
        assert_eq!(code_of(&h, a), "// cleared");
        assert!(w.windows.is_empty());
        assert!(!w.typing());
    }
}
