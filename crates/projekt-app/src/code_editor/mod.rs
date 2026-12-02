//! Native rich code editor for the WGSL and GLSL of the shader nodes: syntax highlighting,
//! line numbers, compile errors (wavy underline, gutter marker, hover, list), completion,
//! auto-indentation, comment toggling, bracket pairing and find.
//!
//! The text stays a plain `String` owned by the caller (the code buffer): the editor edits it
//! through egui's `TextEdit`, so the caret, selection, clipboard, IME and undo of egui keep
//! working; the editor only intercepts the keys it gives a meaning to.

mod completion;
mod diagnostics;
mod edit;
mod highlight;

use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Align, Color32, FontId, Id, Key, Modifiers, Order, Rect, RichText, Sense, Shape, Stroke, Ui, pos2, vec2};

pub use diagnostics::{Diagnostic, parse as parse_diagnostics};
pub use highlight::Language;

use completion::{Item, ItemKind};
use edit::{INDENT, byte_to_char, char_to_byte, closer, find_matches, line_end, offset_of_line};

/// Size of the monospace font, in points.
const FONT_SIZE: f32 = 14.0;
/// Rows of the completion popup.
const POPUP_ROWS: usize = 10;
/// Brackets that the editor pairs.
const BRACKETS: &str = "()[]{}";

/// Editor state kept between frames (the text itself is owned by the caller).
#[derive(Default)]
pub struct CodeEditor {
    find: Option<Find>,
    completion: Option<Completion>,
    /// Selection to apply on the next frame, byte offsets; `focus` gives the keyboard focus.
    goto: Option<Goto>,
    /// The caret must be scrolled into view on this frame.
    reveal: bool,
}

#[derive(Default)]
struct Find {
    query: String,
    /// Index of the match selected last, in `find_matches` order.
    current: usize,
    focus_query: bool,
}

#[derive(Default)]
struct Completion {
    /// Opened by Ctrl+Space: stays open with an empty prefix.
    forced: bool,
    selected: usize,
}

struct Goto {
    start: usize,
    end: usize,
}

/// Parameters of [`CodeEditor::show`] that come from the node.
pub struct Options<'a> {
    /// Identity of the editor: distinct per edited node, so that the caret is per node.
    pub id: Id,
    pub language: Language,
    pub diagnostics: &'a [Diagnostic],
}

/// Keyboard action, decided from the input before the text field sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Newline,
    Indent { outdent: bool },
    Comment,
    Find,
    Complete,
    CompleteMove(isize),
    CompleteAccept,
    CompleteClose,
    Bracket(char),
    DeletePair,
}

impl CodeEditor {
    /// Shows the editor (find bar, text, gutter, popup) and edits `text`. Returns true if the
    /// text changed this frame.
    pub fn show(&mut self, ui: &mut Ui, text: &mut String, opts: &Options<'_>) -> bool {
        let id = opts.id;
        let lang = opts.language;
        let mut changed = false;

        if let Some(g) = self.goto.take() {
            set_selection(ui.ctx(), id, text, g.start, g.end);
            ui.memory_mut(|m| m.request_focus(id));
            self.reveal = true;
        }
        let focused = ui.memory(|m| m.has_focus(id));
        if focused {
            let (caret, _) = selection(ui.ctx(), id, text);
            let pair_deletable = is_pair_at(text, caret);
            for action in take_actions(ui, self.completion.is_some(), pair_deletable) {
                changed |= self.apply(ui.ctx(), id, text, action, lang);
            }
        }

        if self.find.is_some() {
            self.show_find(ui, text);
        }

        let font = FontId::monospace(FONT_SIZE);
        let line_count = text.matches('\n').count() + 1;
        let digit_width = ui.fonts_mut(|f| f.glyph_width(&font, '0'));
        let digits = line_count.to_string().len().max(3);
        let gutter_w = digits as f32 * digit_width + 22.0;
        let palette = &highlight::Palette::DARK;
        let bg = ui.visuals().extreme_bg_color;
        let gutter_bg = ui.visuals().faint_bg_color;
        let matches = self.find.as_ref().map(|f| find_matches(text, &f.query)).unwrap_or_default();
        let diag_lines: Vec<usize> = opts.diagnostics.iter().filter_map(|d| d.line).collect();

        let frame = egui::Frame::NONE.fill(bg).corner_radius(4.0).stroke(Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color));
        let inner = frame.show(ui, |ui| {
            let slot = ui.painter().add(Shape::Noop);
            let out = egui::TextEdit::multiline(text)
                .id(id)
                .font(font.clone())
                .frame(egui::Frame::NONE)
                .margin(egui::Margin { left: gutter_w.ceil() as i8, ..Default::default() })
                .desired_width(f32::INFINITY)
                .desired_rows(line_count.max(12))
                .lock_focus(true)
                .layouter(&mut |ui, buf, _wrap| {
                    let job = highlight::layout_job(buf.as_str(), lang, &font, palette);
                    ui.fonts_mut(|f| f.layout_job(job))
                })
                .show(ui);
            (out, slot)
        });
        let (out, slot) = inner.inner;
        let typed = out.response.changed();
        changed |= typed;
        let galley = out.galley.clone();
        let origin = out.galley_pos;
        let area = out.response.rect;
        let caret_now = out.cursor_range.map(|r| r.primary.index.0).map(|c| char_to_byte(text, c));
        let focused_now = ui.memory(|m| m.has_focus(id));

        // Current line and find matches, drawn under the text.
        let mut backdrop = Vec::new();
        if let Some(caret) = caret_now.filter(|_| focused_now) {
            let r = galley.pos_from_cursor(CCursor::new(byte_to_char(text, caret)));
            let y0 = origin.y + r.top();
            backdrop.push(Shape::rect_filled(
                Rect::from_min_max(pos2(area.left(), y0), pos2(area.right(), origin.y + r.bottom())),
                0.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 14),
            ));
        }
        for &(a, b) in &matches {
            let ra = galley.pos_from_cursor(CCursor::new(byte_to_char(text, a)));
            let rb = galley.pos_from_cursor(CCursor::new(byte_to_char(text, b)));
            if (ra.top() - rb.top()).abs() < 1.0 {
                backdrop.push(Shape::rect_filled(
                    Rect::from_min_max(pos2(origin.x + ra.left(), origin.y + ra.top()), pos2(origin.x + rb.left(), origin.y + ra.bottom())),
                    2.0,
                    Color32::from_rgba_unmultiplied(230, 180, 60, 70),
                ));
            }
        }
        ui.painter().set(slot, Shape::Vec(backdrop));

        // Gutter: line numbers, the current one brighter, and markers for the errors.
        let gutter = Rect::from_min_size(area.min, vec2(gutter_w, area.height()));
        ui.painter().rect_filled(gutter, 0.0, gutter_bg);
        let caret_line = caret_now.filter(|_| focused_now).map(|c| text[..c].matches('\n').count() + 1);
        let painter = ui.painter();
        let mut line_no = 1usize;
        let mut at_line_start = true;
        let mut line_rows: Vec<(usize, f32)> = Vec::new();
        for row in &galley.rows {
            let y = origin.y + row.pos.y;
            if at_line_start {
                let color = if caret_line == Some(line_no) { palette.text } else { Color32::from_gray(110) };
                painter.text(
                    pos2(area.left() + gutter_w - 8.0, y),
                    egui::Align2::RIGHT_TOP,
                    line_no.to_string(),
                    font.clone(),
                    color,
                );
                if diag_lines.contains(&line_no) {
                    painter.circle_filled(pos2(area.left() + 8.0, y + digit_width * 0.2 + 7.0), 4.0, Color32::from_rgb(235, 90, 90));
                }
                line_rows.push((line_no, y));
            }
            at_line_start = row.ends_with_newline;
            if at_line_start {
                line_no += 1;
            }
        }

        // Wavy underline of the errors, with the message on hover.
        for (i, d) in opts.diagnostics.iter().enumerate() {
            let Some(line) = d.line.filter(|&l| l >= 1 && l <= line_count) else { continue };
            let line_start_b = offset_of_line(text, line - 1);
            let line_end_b = line_end(text, line_start_b);
            let start_b = (line_start_b + char_to_byte(&text[line_start_b..line_end_b], d.column.saturating_sub(1))).min(line_end_b);
            let end_b = span_end(text, start_b, line_end_b);
            let ra = galley.pos_from_cursor(CCursor::new(byte_to_char(text, start_b)));
            let rb = galley.pos_from_cursor(CCursor::new(byte_to_char(text, end_b)));
            if (ra.top() - rb.top()).abs() >= 1.0 {
                continue;
            }
            let (x0, x1) = (origin.x + ra.left(), (origin.x + rb.left()).max(origin.x + ra.left() + 4.0));
            let base = origin.y + ra.bottom() - 2.0;
            let mut points = Vec::new();
            let mut x = x0;
            let mut up = false;
            while x < x1 {
                points.push(pos2(x, if up { base - 2.0 } else { base }));
                up = !up;
                x += 2.0;
            }
            points.push(pos2(x1, base));
            painter.add(Shape::line(points, Stroke::new(1.2, Color32::from_rgb(235, 90, 90))));
            let hover = Rect::from_min_max(pos2(x0, origin.y + ra.top()), pos2(x1, base + 3.0));
            ui.interact(hover, id.with(("diagnostic", i)), Sense::hover()).on_hover_text(&d.message);
        }

        if self.reveal {
            self.reveal = false;
            if let Some(caret) = caret_now {
                let r = galley.pos_from_cursor(CCursor::new(byte_to_char(text, caret)));
                ui.scroll_to_rect(r.translate(origin.to_vec2()), Some(Align::Center));
            }
        }

        // Completion: opened while typing an identifier or by Ctrl+Space, refreshed each frame.
        if focused_now {
            if let Some(caret) = caret_now {
                self.refresh_completion(text, caret, lang, typed);
                if let Some(c) = self.completion.as_ref() {
                    let items = visible_items(text, caret, lang);
                    if items.is_empty() {
                        self.completion = None;
                    } else {
                        let sel = c.selected.min(items.len() - 1);
                        let anchor = origin + galley.pos_from_cursor(CCursor::new(byte_to_char(text, caret))).left_bottom().to_vec2();
                        let mut accepted = None;
                        egui::Area::new(id.with("completion")).order(Order::Foreground).fixed_pos(anchor).show(ui.ctx(), |ui| {
                            egui::Frame::popup(ui.style()).show(ui, |ui| {
                                for (i, item) in items.iter().take(POPUP_ROWS).enumerate() {
                                    ui.horizontal(|ui| {
                                        let label = RichText::new(item.label).monospace();
                                        if ui.selectable_label(i == sel, label).clicked() {
                                            accepted = Some(i);
                                        }
                                        ui.weak(kind_name(item.kind));
                                    });
                                }
                            });
                        });
                        if let Some(i) = accepted {
                            changed |= self.accept(ui.ctx(), id, text, lang, i);
                        } else if let Some(c) = self.completion.as_mut() {
                            c.selected = sel;
                        }
                    }
                }
            }
        } else {
            self.completion = None;
        }
        changed
    }

    /// Lists the compile errors under the editor: a click on one moves the caret to it.
    pub fn show_diagnostics(&mut self, ui: &mut Ui, text: &str, diagnostics: &[Diagnostic], id: Id) {
        for d in diagnostics {
            let color = Color32::from_rgb(255, 150, 150);
            match d.line {
                Some(line) => {
                    let text_line = match line.checked_sub(1) {
                        Some(l) => offset_of_line(text, l),
                        None => 0,
                    };
                    let end = line_end(text, text_line);
                    let target = (text_line + char_to_byte(&text[text_line..end], d.column.saturating_sub(1))).min(end);
                    let label = egui::Label::new(RichText::new(format!("{line}:{}  {}", d.column, d.message)).monospace().color(color))
                        .sense(Sense::click())
                        .wrap();
                    if ui.add(label).on_hover_text(projekt_i18n::t!("panel.code.goto")).clicked() {
                        self.goto = Some(Goto { start: target, end: target });
                        ui.memory_mut(|m| m.request_focus(id));
                    }
                }
                None => {
                    ui.label(RichText::new(&d.message).monospace().color(color));
                }
            }
        }
    }

    /// Opens, refreshes or closes the completion popup after a frame.
    fn refresh_completion(&mut self, text: &str, caret: usize, lang: Language, typed: bool) {
        let (_, prefix) = completion::word_before(text, caret);
        if let Some(c) = self.completion.as_mut() {
            if prefix.is_empty() && !c.forced {
                self.completion = None;
            }
        } else if typed && !prefix.is_empty() && !visible_items(text, caret, lang).is_empty() {
            self.completion = Some(Completion::default());
        }
    }

    /// Replaces the prefix before the caret by the candidate `index` of the popup.
    fn accept(&mut self, ctx: &egui::Context, id: Id, text: &mut String, lang: Language, index: usize) -> bool {
        let (caret, _) = selection(ctx, id, text);
        let items = visible_items(text, caret, lang);
        self.completion = None;
        let Some(item) = items.get(index) else { return false };
        let (start, _) = completion::word_before(text, caret);
        text.replace_range(start..caret, item.label);
        set_selection(ctx, id, text, start + item.label.len(), start + item.label.len());
        true
    }

    fn apply(&mut self, ctx: &egui::Context, id: Id, text: &mut String, action: Action, lang: Language) -> bool {
        let (caret, (start, end)) = selection(ctx, id, text);
        match action {
            Action::Newline => {
                text.replace_range(start..end, "");
                let s = start;
                let (insert, offset) = edit::newline(text, s);
                text.insert_str(s, &insert);
                set_selection(ctx, id, text, s + offset, s + offset);
                true
            }
            Action::Indent { outdent } => {
                if outdent || start != end && text[start..end].contains('\n') {
                    let (new, s, e) = edit::indent_lines(text, start, end, outdent);
                    *text = new;
                    set_selection(ctx, id, text, s, e);
                    true
                } else {
                    text.replace_range(start..end, INDENT);
                    set_selection(ctx, id, text, start + INDENT.len(), start + INDENT.len());
                    true
                }
            }
            Action::Comment => {
                let (new, s, e) = edit::toggle_comment(text, start, end);
                *text = new;
                set_selection(ctx, id, text, s, e);
                true
            }
            Action::Find => {
                let find = self.find.get_or_insert_with(Find::default);
                if start != end && !text[start..end].contains('\n') {
                    find.query = text[start..end].to_string();
                    find.current = 0;
                }
                find.focus_query = true;
                false
            }
            Action::Complete => {
                self.completion = Some(Completion { forced: true, selected: 0 });
                false
            }
            Action::CompleteMove(delta) => {
                let n = visible_items(text, caret, lang).len();
                if let Some(c) = self.completion.as_mut() {
                    let last = n.saturating_sub(1) as isize;
                    c.selected = (c.selected as isize + delta).clamp(0, last) as usize;
                }
                false
            }
            Action::CompleteAccept => {
                let index = self.completion.as_ref().map_or(0, |c| c.selected);
                if visible_items(text, caret, lang).is_empty() {
                    self.completion = None;
                    return self.apply(ctx, id, text, Action::Newline, lang);
                }
                self.accept(ctx, id, text, lang, index)
            }
            Action::CompleteClose => {
                self.completion = None;
                false
            }
            Action::Bracket(c) => {
                if let Some(close) = closer(c).filter(|_| start != end) {
                    let inner = text[start..end].to_string();
                    text.replace_range(start..end, &format!("{c}{inner}{close}"));
                    set_selection(ctx, id, text, start + c.len_utf8(), start + c.len_utf8() + inner.len());
                    return true;
                }
                if closer(c).is_none() && text[caret..].starts_with(c) {
                    set_selection(ctx, id, text, caret + c.len_utf8(), caret + c.len_utf8());
                    return false;
                }
                let next = text[caret..].chars().next();
                match closer(c) {
                    Some(close) if next.is_none_or(|n| n.is_whitespace() || BRACKETS.contains(n)) => {
                        text.insert_str(caret, &format!("{c}{close}"));
                        set_selection(ctx, id, text, caret + 1, caret + 1);
                    }
                    _ => {
                        text.insert(caret, c);
                        set_selection(ctx, id, text, caret + c.len_utf8(), caret + c.len_utf8());
                    }
                }
                true
            }
            Action::DeletePair => {
                if is_pair_at(text, caret) {
                    let prev = text[..caret].chars().next_back().map_or(0, |c| c.len_utf8());
                    let next = text[caret..].chars().next().map_or(0, |c| c.len_utf8());
                    text.replace_range(caret - prev..caret + next, "");
                    set_selection(ctx, id, text, caret - prev, caret - prev);
                    return true;
                }
                false
            }
        }
    }

    /// Find bar: query field, matches count, previous and next match, close.
    fn show_find(&mut self, ui: &mut Ui, text: &str) {
        let Some(find) = self.find.as_mut() else { return };
        let matches = find_matches(text, &find.query);
        let mut step: Option<usize> = None;
        let mut close = false;
        ui.horizontal(|ui| {
            ui.label(projekt_i18n::t!("panel.code.find.label"));
            let r = ui.add(egui::TextEdit::singleline(&mut find.query).desired_width(220.0));
            if find.focus_query {
                r.request_focus();
                find.focus_query = false;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                step = Some(1);
            }
            if r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                close = true;
            }
            if matches.is_empty() {
                ui.weak(projekt_i18n::t!("panel.code.find.none"));
            } else {
                let current = find.current.min(matches.len() - 1) + 1;
                ui.weak(format!("{current} / {}", matches.len()));
            }
            if ui.button(projekt_i18n::t!("panel.code.find.previous")).clicked() {
                step = Some(usize::MAX);
            }
            if ui.button(projekt_i18n::t!("panel.code.find.next")).clicked() {
                step = Some(1);
            }
            if ui.button("✕").on_hover_text(projekt_i18n::t!("panel.code.find.close")).clicked() {
                close = true;
            }
        });
        if close {
            self.find = None;
            return;
        }
        if let Some(delta) = step.filter(|_| !matches.is_empty()) {
            let n = matches.len();
            let next = if delta == usize::MAX { (find.current + n - 1) % n } else { (find.current + 1) % n };
            find.current = next;
            let (a, b) = matches[next];
            self.goto = Some(Goto { start: a, end: b });
        }
    }
}

/// End byte of the error span starting at `start`: the identifier there, or else the single
/// character (never past `line_end`).
fn span_end(text: &str, start: usize, line_end: usize) -> usize {
    let rest = &text[start..line_end];
    let word: usize = rest.chars().take_while(|&c| highlight::is_ident_char(c)).map(char::len_utf8).sum();
    if word > 0 {
        start + word
    } else {
        start + rest.chars().next().map_or(0, char::len_utf8)
    }
}

/// Kind of a candidate, as a short label of the popup.
fn kind_name(kind: ItemKind) -> String {
    match kind {
        ItemKind::Keyword => projekt_i18n::t!("panel.code.kind.keyword"),
        ItemKind::Type => projekt_i18n::t!("panel.code.kind.type"),
        ItemKind::Function => projekt_i18n::t!("panel.code.kind.function"),
        ItemKind::Variable => projekt_i18n::t!("panel.code.kind.variable"),
    }
}

/// Candidates matching the identifier before `caret`.
fn visible_items(text: &str, caret: usize, lang: Language) -> Vec<Item> {
    let (_, prefix) = completion::word_before(text, caret);
    let items = completion::candidates(lang);
    completion::filter(&items, prefix).into_iter().copied().collect()
}

/// True if the caret sits between an opening bracket and its closing one.
fn is_pair_at(text: &str, caret: usize) -> bool {
    let prev = text[..caret].chars().next_back();
    let next = text[caret..].chars().next();
    matches!((prev, next), (Some(p), Some(n)) if closer(p) == Some(n))
}

/// Selection of the editor as byte offsets: `(caret, (start, end))`. Without state, the end
/// of the text.
fn selection(ctx: &egui::Context, id: Id, text: &str) -> (usize, (usize, usize)) {
    let range = TextEditState::load(ctx, id).and_then(|s| s.cursor.char_range());
    match range {
        Some(r) => {
            let [lo, hi] = r.sorted_cursors();
            let (a, b) = (char_to_byte(text, lo.index.0), char_to_byte(text, hi.index.0));
            (char_to_byte(text, r.primary.index.0), (a, b))
        }
        None => (text.len(), (text.len(), text.len())),
    }
}

/// Sets the selection `a..b` (byte offsets) of the editor, the caret at `b` side as primary.
fn set_selection(ctx: &egui::Context, id: Id, text: &str, a: usize, b: usize) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    let range = CCursorRange::two(CCursor::new(byte_to_char(text, a)), CCursor::new(byte_to_char(text, b)));
    state.cursor.set_char_range(Some(range));
    state.store(ctx, id);
}

/// Keys the editor handles, consumed from the input so that the text field does not act on them.
fn take_actions(ui: &Ui, completing: bool, pair_deletable: bool) -> Vec<Action> {
    ui.input_mut(|i| {
        let mut out = Vec::new();
        if i.consume_key(Modifiers::COMMAND, Key::Space) {
            out.push(Action::Complete);
            i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t == " "));
        }
        if i.consume_key(Modifiers::COMMAND, Key::Slash) {
            out.push(Action::Comment);
            i.events.retain(|e| !matches!(e, egui::Event::Text(t) if t == "/"));
        }
        if i.consume_key(Modifiers::COMMAND, Key::F) {
            out.push(Action::Find);
        }
        if completing {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                out.push(Action::CompleteMove(1));
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                out.push(Action::CompleteMove(-1));
            }
            if i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::NONE, Key::Tab) {
                out.push(Action::CompleteAccept);
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                out.push(Action::CompleteClose);
            }
        }
        if i.consume_key(Modifiers::NONE, Key::Enter) {
            out.push(Action::Newline);
        }
        if i.consume_key(Modifiers::SHIFT, Key::Tab) {
            out.push(Action::Indent { outdent: true });
        }
        if i.consume_key(Modifiers::NONE, Key::Tab) {
            out.push(Action::Indent { outdent: false });
        }
        if pair_deletable && i.consume_key(Modifiers::NONE, Key::Backspace) {
            out.push(Action::DeletePair);
        }
        i.events.retain(|e| match e {
            egui::Event::Text(t) => {
                let mut chars = t.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if BRACKETS.contains(c) => {
                        out.push(Action::Bracket(c));
                        false
                    }
                    _ => true,
                }
            }
            _ => true,
        });
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_are_detected_around_the_caret() {
        assert!(is_pair_at("f()", 2));
        assert!(is_pair_at("[]", 1));
        assert!(!is_pair_at("(x)", 2));
        assert!(!is_pair_at("(", 1));
    }

}
