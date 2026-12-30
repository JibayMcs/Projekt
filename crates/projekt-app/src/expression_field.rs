//! Typing of the expressions of the parameters panel (see `docs/dev/td/expressions.md`): the
//! texts being typed ([`Drafts`]), their field with its completion, and where an error lies.
//!
//! A text reaches the graph when it is validated (Enter, or the focus leaves the field), as one
//! `SetExpression`: one undo step. A text the graph refuses (unknown node, cycle...) stays in its
//! field with the reason under it, and is never lost: Escape gives it up.

use std::collections::BTreeMap;

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{FontId, Id, Key, KeyboardShortcut, Modifiers, Rect, Ui};
use projekt_engine::{Engine, ExpressionError};
use projekt_graph::expression::{citations, quote};
use projekt_graph::{Command, Graph, History, Node, NodeId, ParamDef, ParamKind};

use crate::code_editor::completion::{self, Item, POPUP_ROWS};
use crate::code_editor::{Language, highlight};
use crate::theme;

/// What is wrong with an expression, and where (line and column, from 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub position: Option<(usize, usize)>,
    pub message: String,
}

/// Expression suggested by an empty field.
const EXAMPLE: &str = "sin(time)";

impl Problem {
    /// Text shown under the field. The line is only told when `text` has several.
    pub fn describe(&self, text: &str) -> String {
        let shown = match self.position {
            Some((line, column)) if text.contains('\n') => projekt_i18n::t!("engine.expression.located", line = line, column = column, message = self.message),
            Some((_, column)) => projekt_i18n::t!("expression.error.column", column = column, message = self.message),
            None => self.message.clone(),
        };
        // A French quotation mark never wraps away from the name it surrounds.
        shown.replace("\u{ab} ", "\u{ab}\u{a0}").replace(" \u{bb}", "\u{a0}\u{bb}")
    }
}

impl From<&ExpressionError> for Problem {
    fn from(e: &ExpressionError) -> Self {
        Self { position: e.position, message: e.message.clone() }
    }
}

/// Channels node an expression can read, for the completion.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// What `ch` takes: the name, or `name#id` when several nodes have that name.
    pub name: String,
    pub channels: Vec<(String, f32)>,
}

/// Name by which an expression of the level of `reader` designates `source`.
pub fn designation(g: &Graph, reader: NodeId, source: NodeId) -> String {
    let name = g.node(source).map_or_else(|| "?".to_string(), |n| n.name.clone());
    match g.expression_source(g.parent_of(reader), &name) {
        Err(projekt_graph::GraphError::ExpressionSourceAmbiguous { .. }) => format!("{name}#{}", source.0),
        _ => name,
    }
}

/// Channels nodes the expressions of `node` can read.
pub fn sources(g: &Graph, engine: &Engine, node: NodeId) -> Vec<Source> {
    crate::binding::sources(g, node)
        .into_iter()
        .filter(|(id, _)| *id != node)
        .map(|(id, _)| Source { name: designation(g, node, id), channels: engine.channels(id).to_vec() })
        .collect()
}

/// State of one key of a setting (the whole parameter, or a component) computed by an
/// expression, or being given one.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyView {
    pub key: String,
    /// Component, with its letter; `None`: the whole parameter.
    pub component: Option<(usize, &'static str)>,
    /// Text in the graph, `None` while the first one is typed.
    pub committed: Option<String>,
    pub problem: Option<Problem>,
}

/// Keys of the components of a colour or a vector, with their letter. Empty for the others.
pub fn component_keys(p: &ParamDef) -> Vec<(String, &'static str)> {
    let letters: &[(&str, &str)] = match p.type_ {
        ParamKind::Color => &[("r", "R"), ("g", "G"), ("b", "B"), ("a", "A")],
        ParamKind::Vec2 => &[("x", "X"), ("y", "Y")],
        ParamKind::Vec3 => &[("x", "X"), ("y", "Y"), ("z", "Z")],
        _ => &[],
    };
    letters.iter().map(|(suffix, letter)| (format!("{}.{suffix}", p.id), *letter)).collect()
}

/// True if an expression can compute the setting `p` of a node of this kind.
pub fn accepts(def: &projekt_graph::NodeKindDef, p: &ParamDef) -> bool {
    !def.structural && def.id != projekt_graph::replicator::KIND_REPLICATOR && p.type_ != ParamKind::Points
}

/// `warning` without the errors of the expressions of `node`, which are shown under their setting.
pub fn other_warnings(warning: &str, node: &Node, engine: &Engine) -> Option<String> {
    let mut rest = warning.to_string();
    for key in node.expressions.keys() {
        if let Some(e) = engine.expression_error(node.id, key) {
            rest = rest.replacen(&projekt_i18n::t!("engine.expression.failed", param = key, message = e), "", 1);
        }
    }
    let left: Vec<&str> = rest.split(" ; ").filter(|t| !t.trim().is_empty()).collect();
    (!left.is_empty()).then(|| left.join(" ; "))
}

/// How the typing of an expression ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Enter.
    Validated,
    /// The focus went elsewhere.
    Left,
}

/// A text being typed, or refused by the graph.
#[derive(Default)]
struct Draft {
    text: String,
    /// The field takes the focus when it is next drawn.
    focus: bool,
    /// The field has the focus.
    typing: bool,
    /// Why the graph refused the text, until it changes.
    refused: Option<Problem>,
    completing: bool,
    /// Asked with Ctrl+Space: every name is offered, even before anything is typed.
    asked: bool,
    /// Candidate chosen with the arrows.
    selected: Option<usize>,
    popup: Option<Rect>,
    /// Pass in which the field was last drawn.
    seen: u64,
}

/// The expressions being typed, by node and key.
#[derive(Default)]
pub struct Drafts {
    map: BTreeMap<(NodeId, String), Draft>,
}

fn field_id(node: NodeId, key: &str) -> Id {
    Id::unique(("expression-field", node.0, key))
}

impl Drafts {
    /// Starts typing the expression `key` of `node`, the caret after `text`. `completing`: the
    /// text is the start of what is being typed, to complete right away.
    pub fn open(&mut self, ctx: &egui::Context, node: NodeId, key: &str, text: String, completing: bool) {
        set_caret(ctx, field_id(node, key), &text, text.len());
        let draft = Draft { text, focus: true, typing: true, seen: ctx.cumulative_pass_nr(), completing, ..Default::default() };
        self.map.insert((node, key.to_string()), draft);
    }

    /// True if an expression of `node` is being typed or was refused.
    pub fn concerns(&self, node: NodeId) -> bool {
        self.map.keys().any(|(n, _)| *n == node)
    }

    /// Keys of `p` that have an expression, in the graph or being typed: the whole parameter
    /// first, then the components.
    pub fn views(&self, g: &Graph, engine: &Engine, node: NodeId, p: &ParamDef) -> Vec<KeyView> {
        let Some(n) = g.node(node) else { return Vec::new() };
        if n.expressions.is_empty() && !self.concerns(node) {
            return Vec::new();
        }
        let components = component_keys(p).into_iter().enumerate().map(|(i, (key, letter))| (key, Some((i, letter))));
        std::iter::once((p.id.clone(), None))
            .chain(components)
            .filter_map(|(key, component)| {
                let committed = n.expressions.get(&key).map(|e| e.text.clone());
                let draft = self.map.get(&(node, key.clone()));
                if committed.is_none() && draft.is_none() {
                    return None;
                }
                let problem = match draft {
                    Some(d) if committed.as_deref() != Some(d.text.as_str()) => d.refused.clone(),
                    _ => engine.expression_error(node, &key).map(Problem::from),
                };
                Some(KeyView { key, component, committed, problem })
            })
            .collect()
    }

    /// Text shown in the field of `view`.
    pub fn text<'a>(&'a self, node: NodeId, view: &'a KeyView) -> &'a str {
        match self.map.get(&(node, view.key.clone())) {
            Some(d) => &d.text,
            None => view.committed.as_deref().unwrap_or_default(),
        }
    }

    /// Field of the expression of `view`, as wide as `ui`: code font, wrapped, the error
    /// underlined. Returns how the typing ended, when it did this frame: the caller then calls
    /// [`Drafts::finish`].
    pub fn field(&mut self, ui: &mut Ui, node: NodeId, view: &KeyView, sources: &[Source]) -> Option<End> {
        let slot = (node, view.key.clone());
        let id = field_id(node, &view.key);
        let mut draft = self.map.remove(&slot).unwrap_or_else(|| Draft { text: view.committed.clone().unwrap_or_default(), ..Default::default() });
        draft.seen = ui.ctx().cumulative_pass_nr();
        if std::mem::take(&mut draft.focus) {
            ui.memory_mut(|m| m.request_focus(id));
        }
        let mut end = None;
        let mut cancelled = false;
        if ui.memory(|m| m.has_focus(id)) {
            let caret = caret(ui.ctx(), id, &draft.text);
            let (items, citing) = if draft.completing { suggestions(&draft.text, caret, sources, draft.asked) } else { (Vec::new(), false) };
            match take_key(ui, !items.is_empty(), citing || draft.selected.is_some()) {
                Some(Press::Complete) => (draft.completing, draft.asked, draft.selected) = (true, true, None),
                Some(Press::Move(step)) => {
                    let last = items.len() as isize - 1;
                    draft.selected = Some(draft.selected.map_or(if step > 0 { 0 } else { last }, |s| (s as isize + step).clamp(0, last)) as usize);
                }
                Some(Press::Accept) => {
                    let chosen = draft.selected.unwrap_or(0).min(items.len() - 1);
                    accept(ui.ctx(), id, &mut draft, &items[chosen]);
                }
                Some(Press::Close) => draft.completing = false,
                Some(Press::Validate) => end = Some(End::Validated),
                Some(Press::Cancel) => cancelled = true,
                None => {}
            }
        }
        if end.is_some() || cancelled {
            ui.memory_mut(|m| m.surrender_focus(id));
        }

        let font = FontId::monospace(theme::TEXT_MONO);
        let mark = view.problem.as_ref().and_then(|p| byte_of(&draft.text, p.position?));
        let mut layouter = |ui: &Ui, buffer: &dyn egui::TextBuffer, wrap: f32| {
            let mut job = highlight::layout_job(buffer.as_str(), Language::Rhai, &font, &highlight::Palette::DARK);
            job.wrap.max_width = wrap;
            if let Some(at) = mark {
                underline(&mut job, at);
            }
            ui.fonts_mut(|f| f.layout_job(job))
        };
        let out = egui::TextEdit::multiline(&mut draft.text)
            .id(id)
            .font(font.clone())
            .margin(theme::FIELD_MARGIN)
            .hint_text(egui::RichText::new(EXAMPLE).monospace())
            .desired_rows(1)
            .desired_width(f32::INFINITY)
            .min_size(egui::vec2(0.0, theme::CONTROL_HEIGHT))
            .align(egui::Align2::LEFT_CENTER)
            .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
            // Escape and Tab belong to the field and its completion (see `take_key`).
            .event_filter(egui::EventFilter { escape: true, tab: draft.completing, horizontal_arrows: true, vertical_arrows: true })
            .layouter(&mut layouter)
            .show(ui);
        let response = &out.response.response;
        if response.changed() {
            draft.refused = None;
            draft.completing = true;
            draft.asked = false;
            draft.selected = None;
        }

        // The popup is not "elsewhere": a click in it keeps the focus of the field.
        let mut left = response.lost_focus() && end.is_none() && !cancelled;
        let in_popup = draft.popup.is_some_and(|r| ui.input(|i| i.pointer.latest_pos()).is_some_and(|p| r.contains(p)));
        if left && draft.completing && in_popup && ui.input(|i| i.pointer.any_released() || i.pointer.any_pressed()) {
            ui.memory_mut(|m| m.request_focus(id));
            left = false;
        }
        // Escape pressed before the field could keep it for itself.
        if left && ui.input(|i| i.key_pressed(Key::Escape)) {
            (left, cancelled) = (false, true);
        }
        if left {
            end = Some(End::Left);
        }
        draft.typing = ui.memory(|m| m.has_focus(id));

        draft.popup = None;
        if draft.typing && draft.completing {
            let at = caret(ui.ctx(), id, &draft.text);
            let (items, citing) = suggestions(&draft.text, at, sources, draft.asked);
            if items.is_empty() {
                draft.completing = false;
            } else {
                let place = out.galley.pos_from_cursor(CCursor::new(chars_before(&draft.text, at))).translate(out.galley_pos.to_vec2());
                let rows: Vec<(&str, &str)> = items.iter().map(|s| (s.label.as_str(), s.detail.as_str())).collect();
                // The first candidate is lit only where Enter takes it.
                let lit = draft.selected.or(citing.then_some(0));
                let (clicked, rect) = completion::popup(ui.ctx(), id.with("completion"), place, &rows, lit);
                draft.popup = Some(rect);
                if let Some(i) = clicked {
                    accept(ui.ctx(), id, &mut draft, &items[i]);
                    ui.memory_mut(|m| m.request_focus(id));
                }
            }
        }

        let unchanged = view.committed.as_deref() == Some(draft.text.as_str());
        if !cancelled && (draft.typing || end.is_some() || !unchanged) {
            self.map.insert(slot, draft);
        }
        end
    }

    /// Ends the typing of the expression `key` of `node`: applied to the graph in one undo step,
    /// or kept in its field with the reason when the graph refuses it. An emptied text removes
    /// the expression when it is validated, and is given up otherwise.
    pub fn finish(&mut self, h: &mut History, node: NodeId, key: &str, end: End) {
        let slot = (node, key.to_string());
        let Some(mut draft) = self.map.remove(&slot) else { return };
        let Some(n) = h.graph().node(node) else { return };
        let committed = n.expressions.get(key).map(|e| e.text.as_str());
        let text = draft.text.trim().to_string();
        if text.is_empty() {
            if end == End::Validated && committed.is_some() {
                // The key has an expression: nothing to refuse.
                let _ = crate::sync::apply(h, Command::RemoveExpression { node, param: slot.1 }, None);
            }
            return;
        }
        if committed == Some(text.as_str()) {
            return;
        }
        let applied = h
            .graph()
            .parse_expression(node, key, &text)
            .map_err(|e| e.to_string())
            .and_then(|expression| crate::sync::apply(h, Command::SetExpression { node, param: key.to_string(), expression }, None));
        if let Err(message) = applied {
            let position = refused_at(h.graph(), node, key, &text).map(|at| position_of(&text, at));
            draft.refused = Some(Problem { position, message });
            draft.text = text;
            draft.typing = false;
            draft.completing = false;
            // Validated: the field keeps the focus, to correct the text.
            draft.focus = end == End::Validated;
            self.map.insert(slot, draft);
        }
    }

    /// Validates the texts whose field left the screen while they were typed (another node
    /// selected, section closed) and forgets those of removed nodes. Called every frame, `pass`
    /// being the current one.
    pub fn settle(&mut self, h: &mut History, pass: u64) {
        self.map.retain(|(n, _), _| h.graph().node(*n).is_some());
        self.finish_all(h, |d| d.typing && d.seen < pass);
    }

    /// Validates every text being typed.
    pub fn commit(&mut self, h: &mut History) {
        self.finish_all(h, |d| d.typing);
    }

    fn finish_all(&mut self, h: &mut History, which: impl Fn(&Draft) -> bool) {
        let ended: Vec<(NodeId, String)> = self.map.iter().filter(|(_, d)| which(d)).map(|(k, _)| k.clone()).collect();
        for (node, key) in ended {
            self.finish(h, node, &key, End::Left);
        }
    }
}

/// Key press the field handles itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    Complete,
    Move(isize),
    Accept,
    Close,
    Validate,
    Cancel,
}

/// Takes the key pressed for the field, before the text sees it. `listing`: candidates are
/// shown; `enter_accepts`: Enter takes one instead of validating (Tab always does).
fn take_key(ui: &Ui, listing: bool, enter_accepts: bool) -> Option<Press> {
    ui.input_mut(|i| {
        if i.consume_key(Modifiers::COMMAND, Key::Space) {
            i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t == " "));
            return Some(Press::Complete);
        }
        if i.consume_key(Modifiers::NONE, Key::Escape) {
            return Some(if listing { Press::Close } else { Press::Cancel });
        }
        // Shift+Enter is a new line.
        if !i.modifiers.shift && i.consume_key(Modifiers::NONE, Key::Enter) {
            return Some(if listing && enter_accepts { Press::Accept } else { Press::Validate });
        }
        if listing {
            for (key, press) in [(Key::ArrowDown, Press::Move(1)), (Key::ArrowUp, Press::Move(-1)), (Key::Tab, Press::Accept)] {
                if i.consume_key(Modifiers::NONE, key) {
                    return Some(press);
                }
            }
        }
        None
    })
}

/// A completion: `insert` replaces the bytes `from..to` of the text.
#[derive(Clone, Debug, PartialEq)]
struct Suggestion {
    label: String,
    detail: String,
    insert: String,
    from: usize,
    to: usize,
    /// Something else is completed right after (the channel after the node).
    chain: bool,
}

fn accept(ctx: &egui::Context, id: Id, draft: &mut Draft, s: &Suggestion) {
    draft.text.replace_range(s.from..s.to, &s.insert);
    set_caret(ctx, id, &draft.text, s.from + s.insert.len());
    draft.refused = None;
    draft.selected = None;
    draft.completing = s.chain;
    draft.asked = false;
}

/// Where the caret stands in a call of `ch`: the argument being typed, from its first byte.
#[derive(Clone, Debug, PartialEq)]
enum Argument {
    Node { from: usize, typed: String },
    Channel { from: usize, typed: String, node: String },
}

/// Argument of `ch` typed at the end of `before`, if any.
fn argument(before: &str) -> Option<Argument> {
    // Bytes of a string literal at the start of `s`, quotes included, once it is closed.
    fn closed(s: &str) -> Option<usize> {
        let mut chars = s.char_indices().skip(1).peekable();
        while let Some((i, c)) = chars.next() {
            match c {
                '\\' => {
                    chars.next();
                }
                '"' if chars.peek().is_some_and(|(_, c)| *c == '"') => {
                    chars.next();
                }
                '"' => return Some(i + 1),
                _ => {}
            }
        }
        None
    }
    /// What is typed of a literal not closed yet; `None` if it is something else.
    fn typed(s: &str) -> Option<String> {
        match s.strip_prefix('"') {
            Some(t) => Some(t.to_string()),
            None => s.is_empty().then(String::new),
        }
    }
    let (at, _) = before.rmatch_indices("ch").find(|(i, _)| {
        let word = !before[..*i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.');
        word && before[i + 2..].trim_start().starts_with('(')
    })?;
    let first = before[at..].split_once('(')?.1.trim_start();
    let from = before.len() - first.len();
    let Some(end) = first.starts_with('"').then(|| closed(first)).flatten() else {
        return typed(first).map(|typed| Argument::Node { from, typed });
    };
    let second = first[end..].trim_start().strip_prefix(',')?.trim_start();
    if second.starts_with('"') && closed(second).is_some() {
        return None;
    }
    let node = citations(&format!("ch({},", &first[..end])).ok()?.first()?.name.clone();
    typed(second).map(|typed| Argument::Channel { from: before.len() - second.len(), typed, node })
}

/// Candidates at the byte `caret` of `text`, and whether they complete a call of `ch` (its text
/// is then unfinished). `asked`: also offered before anything is typed.
fn suggestions(text: &str, caret: usize, sources: &[Source], asked: bool) -> (Vec<Suggestion>, bool) {
    let after = &text[caret..];
    if let Some(argument) = argument(&text[..caret]) {
        let (from, typed, names): (usize, String, Vec<(String, String)>) = match &argument {
            Argument::Node { from, typed } => (*from, typed.to_lowercase(), sources.iter().map(|s| (s.name.clone(), projekt_i18n::t!("expression.kind.node"))).collect()),
            Argument::Channel { from, typed, node } => {
                let channels = sources.iter().find(|s| s.name == *node).map(|s| s.channels.as_slice()).unwrap_or_default();
                (*from, typed.to_lowercase(), channels.iter().map(|(c, v)| (c.clone(), theme::format_value(*v))).collect())
            }
        };
        let is_node = matches!(argument, Argument::Node { .. });
        // What is left of the literal when it is typed again in its middle.
        let to = caret + usize::from(after.starts_with('"'));
        let rest = text[to..].trim_start();
        let tail = match is_node {
            true if !rest.starts_with(',') => ", \"",
            false if !rest.starts_with(')') => ")",
            _ => "",
        };
        let mut found: Vec<(String, String)> = names.into_iter().filter(|(n, _)| n.to_lowercase().contains(&typed)).collect();
        found.sort_by_key(|(n, _)| !n.to_lowercase().starts_with(&typed));
        let items = found.into_iter().take(POPUP_ROWS).map(|(label, detail)| Suggestion { insert: format!("{}{tail}", quote(&label)), label, detail, from, to, chain: is_node });
        return (items.collect(), true);
    }
    let (from, word) = completion::word_before(text, caret);
    if word.is_empty() && !asked || word.starts_with(|c: char| c.is_ascii_digit()) {
        return (Vec::new(), false);
    }
    let all = completion::expression_candidates();
    let suggestion = |item: &Item| {
        let function = item.kind == completion::ItemKind::Function;
        let tail = match item.label {
            _ if !function || after.trim_start().starts_with('(') => "",
            completion::CHANNEL_FUNCTION => "(\"",
            _ => "(",
        };
        Suggestion {
            label: item.label.to_string(),
            detail: completion::kind_name(item.kind),
            insert: format!("{}{tail}", item.label),
            from,
            to: caret,
            chain: item.label == completion::CHANNEL_FUNCTION,
        }
    };
    (completion::filter(&all, word).into_iter().take(POPUP_ROWS).map(suggestion).collect(), false)
}

/// Byte of the citation that makes the graph refuse `text`, when one does.
fn refused_at(g: &Graph, node: NodeId, key: &str, text: &str) -> Option<usize> {
    match citations(text) {
        Ok(cited) => cited
            .into_iter()
            .find(|c| {
                let alone = format!("ch({}, \"\")", quote(&c.name));
                // A cycle is only found when the expression is set: tried on a copy.
                let param = key.to_string();
                g.parse_expression(node, key, &alone)
                    .and_then(|expression| History::new(g.clone()).apply(Command::SetExpression { node, param, expression }))
                    .is_err()
            })
            .map(|c| c.span.start),
        // A call without a quoted name: the first one whose text is refused on its own.
        Err(_) => {
            let calls: Vec<usize> = text
                .match_indices("ch")
                .map(|(i, _)| i)
                .filter(|i| !text[..*i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_'))
                .collect();
            let ends = calls.iter().skip(1).copied().chain([text.len()]);
            calls.iter().copied().zip(ends).find(|(_, end)| citations(&text[..*end]).is_err()).map(|(at, _)| at)
        }
    }
}

/// Line and column (from 1) of the byte `at`.
fn position_of(text: &str, at: usize) -> (usize, usize) {
    let before = &text[..at];
    let line = before.rfind('\n').map_or(0, |i| i + 1);
    (before.matches('\n').count() + 1, before[line..].chars().count() + 1)
}

/// Byte at a line and a column (from 1); the end of the text past it.
fn byte_of(text: &str, (line, column): (usize, usize)) -> Option<usize> {
    let start = if line <= 1 { 0 } else { text.match_indices('\n').nth(line - 2)?.0 + 1 };
    Some(text[start..].char_indices().nth(column.saturating_sub(1)).map_or(text.len(), |(i, _)| start + i))
}

/// Underlines the word (or the character) at the byte `at`, in the error colour; at the end of
/// the text (a missing bracket), its last character.
fn underline(job: &mut egui::text::LayoutJob, at: usize) {
    let text = &job.text;
    let at = if at < text.len() { at } else { text.char_indices().next_back().map_or(0, |(i, _)| i) };
    let word: usize = text[at..].chars().take_while(|c| highlight::is_ident_char(*c)).map(char::len_utf8).sum();
    let end = at + if word > 0 { word } else { text[at..].chars().next().map_or(0, char::len_utf8) };
    // Neighbours of the same colour share a section: cut around the word.
    let mut sections = Vec::with_capacity(job.sections.len() + 2);
    for section in job.sections.drain(..) {
        let (from, to) = (section.byte_range.start.0, section.byte_range.end.0);
        let (a, b) = (at.clamp(from, to), end.clamp(from, to));
        for (part, marked) in [(from..a, false), (a..b, true), (b..to, false)] {
            if !part.is_empty() {
                let mut s = section.clone();
                s.byte_range = part.start.into()..part.end.into();
                if marked {
                    s.format.underline = theme::stroke(theme::STROKE_ACCENT, theme::ERROR);
                }
                sections.push(s);
            }
        }
    }
    job.sections = sections;
}

fn chars_before(text: &str, byte: usize) -> usize {
    text[..byte].chars().count()
}

/// Byte of the caret of the field `id` (the end of the text without state).
fn caret(ctx: &egui::Context, id: Id, text: &str) -> usize {
    let chars = TextEditState::load(ctx, id).and_then(|s| s.cursor.char_range()).map(|r| r.primary.index.0);
    chars.and_then(|n| text.char_indices().nth(n)).map_or(text.len(), |(i, _)| i)
}

fn set_caret(ctx: &egui::Context, id: Id, text: &str, byte: usize) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(chars_before(text, byte)))));
    state.store(ctx, id);
}

#[cfg(test)]
mod tests;
