//! Code windows: the code editor of the code nodes (WGSL and GLSL), one window per node.
//!
//! A window is docked in the graph editor area by default, at about 60% of its size. Its title
//! bar holds the buttons to detach it (an operating system window, a viewport, which can go on
//! another screen), to re-dock it and to close it. Closing a detached window with its own close
//! button re-docks it: the code stays open. The text goes to the graph through a [`CodeBuffer`],
//! one per window, as the former inline editor did.

use std::time::{Duration, Instant};

use egui::{Align, Color32, Context, Id, Layout, Rect, RichText, ScrollArea, Ui, ViewportBuilder, ViewportCommand, ViewportId, vec2};
use projekt_engine::Engine;
use projekt_graph::{History, NodeId, registry};

use crate::code::CodeBuffer;
use crate::code_editor::{self, CodeEditor, Language};
use crate::theme;

/// Share of the graph editor area taken by a docked window when it opens.
const DOCKED_SHARE: f32 = 0.6;
/// Smallest height of the editor, whatever the size of the window (points).
const EDITOR_MIN_HEIGHT: f32 = 160.0;
/// Height of the list of compile errors under the editor (points).
const DIAGNOSTICS_HEIGHT: f32 = 120.0;
/// Height of the status line under the editor (points).
const STATUS_HEIGHT: f32 = 24.0;
/// Size of a window when it is detached (points).
const DETACHED_SIZE: [f32; 2] = [900.0, 640.0];
/// Color of the compiled status (the error one is [`theme::ERROR_TEXT`]).
const COMPILED_TEXT: Color32 = Color32::from_rgb(120, 200, 140);

/// Language of the code of a node, for the nodes whose `code` parameter is edited in a code
/// window: `None` for the other nodes.
pub fn language_of(kind: &str) -> Option<Language> {
    let def = registry().get(kind)?;
    def.params.iter().any(|p| p.id == "code").then_some(if kind == "texture.glsl" { Language::Glsl } else { Language::Wgsl })
}

/// Name of a language, as shown in the title (a proper name, not translated).
fn language_name(language: Language) -> &'static str {
    match language {
        Language::Wgsl => "WGSL",
        Language::Glsl => "GLSL",
    }
}

/// Short description of what the code of a language receives, shown on the title's tooltip.
pub fn language_hint(language: Language) -> String {
    match language {
        Language::Wgsl => projekt_i18n::t!("panel.code.wgsl.hint"),
        Language::Glsl => projekt_i18n::t!("panel.code.glsl.hint"),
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
        if let Some(area) = area {
            for (i, w) in self.windows.iter_mut().enumerate().filter(|(_, w)| !w.detached) {
                let node = w.node;
                let title = title_of(history, node, w.language);
                // Each new window starts a little lower and further right than the previous one.
                let offset = vec2(24.0, 24.0) * (i % 6) as f32;
                let rect = Rect::from_min_size(area.min + vec2(24.0, 24.0) + offset, area.size() * DOCKED_SHARE);
                let mut step = Step::Keep;
                let mut focused = false;
                egui::Window::new(title.clone())
                    .id(window_id(node))
                    .title_bar(false)
                    .resizable(true)
                    .collapsible(false)
                    .default_rect(rect)
                    .constrain_to(area)
                    .show(ctx, |ui| {
                        (step, focused) = contents(w, ui, history, engine, now, &title, false);
                    });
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
                let (asked, focused) = egui::CentralPanel::default().show(ui, |ui| contents(w, ui, history, engine, now, &title, true)).inner;
                if step == Step::Keep {
                    step = asked;
                }
                typing |= focused;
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

/// Contents of a code window: the title bar (name, language and buttons), the editor filling the
/// window, the compile status and the list of errors. Returns what the buttons asked for, and
/// whether the editor has the keyboard focus.
fn contents(w: &mut CodeWindow, ui: &mut Ui, history: &mut History, engine: &Engine, now: Instant, title: &str, detached: bool) -> (Step, bool) {
    let node = w.node;
    let language = w.language;
    let editor_id = window_id(node).with("editor");
    w.buffer.sync(history, node, now);
    let mut step = Step::Keep;

    ui.horizontal(|ui| {
        ui.label(RichText::new(title).strong()).on_hover_text(language_hint(language));
        // Right to left: close is the rightmost button.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::icon_button(ui, egui_phosphor::regular::X, &projekt_i18n::t!("window.code.close")).clicked() {
                step = Step::Close;
            }
            if detached {
                if theme::icon_button(ui, egui_phosphor::regular::ARROW_SQUARE_IN, &projekt_i18n::t!("window.code.dock")).clicked() {
                    step = Step::Dock;
                }
            } else if theme::icon_button(ui, egui_phosphor::regular::ARROW_SQUARE_OUT, &projekt_i18n::t!("window.code.detach")).clicked() {
                step = Step::Detach;
            }
        });
    });
    ui.separator();

    let error = engine.error(node);
    let diagnostics = error.map(code_editor::parse_diagnostics).unwrap_or_default();
    // The editor takes what the status line and the list of errors leave.
    let reserved = STATUS_HEIGHT + if error.is_some() { DIAGNOSTICS_HEIGHT } else { 0.0 };
    let height = (ui.available_height() - reserved).max(EDITOR_MIN_HEIGHT);
    let options = code_editor::Options { id: editor_id, language, diagnostics: &diagnostics };
    // Both directions: long lines scroll inside the editor instead of widening the window.
    let changed = ScrollArea::both()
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
            Some(_) => ui.colored_label(theme::ERROR_TEXT, projekt_i18n::t!("panel.code.error")),
            None => ui.colored_label(COMPILED_TEXT, projekt_i18n::t!("panel.code.compiled")),
        };
    });
    if error.is_some() {
        ScrollArea::vertical().id_salt("errors").auto_shrink([false, true]).max_height(DIAGNOSTICS_HEIGHT).show(ui, |ui| {
            w.editor.show_diagnostics(ui, &w.buffer.text, &diagnostics, editor_id);
        });
    }

    let focused = ui.memory(|m| m.has_focus(editor_id));
    (step, focused)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::apply;
    use projekt_graph::{Command, Graph, ParamValue};

    #[test]
    fn code_nodes_are_the_ones_with_a_code_parameter() {
        assert_eq!(language_of("texture.shader"), Some(Language::Wgsl));
        assert_eq!(language_of("texture.glsl"), Some(Language::Glsl));
        assert_eq!(language_of("geometry.shader_material"), Some(Language::Wgsl));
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
