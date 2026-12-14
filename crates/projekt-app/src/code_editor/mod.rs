//! Native rich code editor for the WGSL and GLSL of the shader nodes and the Rhai of the script
//! node: syntax highlighting, line numbers, compile errors (wavy underline, gutter marker, hover, list), completion,
//! auto-indentation, comment toggling, bracket pairing and find.
//!
//! The text stays a plain `String` owned by the caller (the code buffer): the editor edits it
//! through egui's `TextEdit`, so the caret, selection, clipboard, IME and undo of egui keep
//! working; the editor only intercepts the keys it gives a meaning to.

mod completion;
mod diagnostics;
mod edit;
mod highlight;

use egui::epaint::text::FontsView;
use egui::text::{CCursor, CCursorRange};
use egui::text_edit::TextEditState;
use egui::{Align, Color32, FontId, Galley, Id, Key, Modifiers, Order, Rect, RichText, Sense, Shape, Stroke, Ui, pos2, vec2};

pub use diagnostics::{Diagnostic, parse as parse_diagnostics};
pub use highlight::Language;

use completion::{Item, ItemKind};
use edit::{INDENT, byte_to_char, closer, find_matches};
use std::ops::Range;

use crate::theme;
use std::sync::Arc;

/// Size of the monospace font, in points: the code size of the chart.
const FONT_SIZE: f32 = crate::theme::TEXT_MONO;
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
    /// Facts about the text, rebuilt only when the text changes.
    index: TextIndex,
    /// Completion candidates at a caret position, computed once per revision.
    candidates: Option<Candidates>,
}

struct Candidates {
    revision: u64,
    caret: usize,
    language: Language,
    items: Arc<[Item]>,
}

/// Facts about the text computed once per revision (when the buffer differs from the last one
/// seen), so that a frame does not rescan the text: line starts, character starts and the
/// highlighted galley.
#[derive(Default)]
struct TextIndex {
    /// The text the index describes.
    source: String,
    built: bool,
    /// Incremented at each new revision: derived caches compare it to know they are stale.
    revision: u64,
    /// Byte offset of the start of each line; the first is 0.
    line_starts: Vec<usize>,
    /// Byte offset of each character, then the text length.
    char_starts: Vec<usize>,
    /// Highlighted galley of the text, built on demand.
    galley: Option<CachedGalley>,
}

struct CachedGalley {
    language: Language,
    /// Width the lines wrap at.
    wrap: f32,
    /// A tiny galley laid out through egui's cache: egui hands back the same one until it drops
    /// its galleys (fonts, glyph atlas or pixel density changed), which makes ours stale too.
    probe: Arc<Galley>,
    galley: Arc<Galley>,
}

impl TextIndex {
    /// Makes the index describe `text`. Cheap when the text did not change since last call.
    fn update(&mut self, text: &str) {
        if self.built && self.source == text {
            return;
        }
        self.built = true;
        self.revision += 1;
        self.source.clear();
        self.source.push_str(text);
        self.galley = None;
        self.line_starts.clear();
        self.line_starts.push(0);
        self.char_starts.clear();
        for (i, c) in text.char_indices() {
            if c == '\n' {
                self.line_starts.push(i + 1);
            }
            self.char_starts.push(i);
        }
        self.char_starts.push(text.len());
    }

    fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// 0-based line containing the byte offset `at`.
    fn line_of(&self, at: usize) -> usize {
        self.line_starts.partition_point(|&s| s <= at) - 1
    }

    /// Byte range of the 0-based line `line`, newline excluded.
    fn line_span(&self, line: usize) -> (usize, usize) {
        let start = self.line_starts[line];
        let end = self.line_starts.get(line + 1).map_or(self.source.len(), |&next| next - 1);
        (start, end)
    }

    /// Byte offset of the character index `chars` (clamped to the text length).
    fn byte_of_char(&self, chars: usize) -> usize {
        self.char_starts.get(chars).copied().unwrap_or(self.source.len())
    }

    /// Character index of the byte offset `at`.
    fn char_of_byte(&self, at: usize) -> usize {
        self.char_starts.partition_point(|&s| s < at)
    }

    /// Byte offset of `column` (1-based, counted in characters, as naga and the editor do) on
    /// the 1-based `line`, never past the end of that line.
    fn byte_of_column(&self, line: usize, column: usize) -> usize {
        let (start, end) = self.line_span(line - 1);
        let first = self.char_of_byte(start);
        self.byte_of_char(first + column.saturating_sub(1)).min(end)
    }

    /// Highlighted galley of the text, laid out once per revision, language and wrap width (a
    /// line longer than `wrap` continues on the next row, never hidden past the right edge).
    fn galley(&mut self, fonts: &mut FontsView<'_>, lang: Language, font: &FontId, palette: &highlight::Palette, wrap: f32) -> Arc<Galley> {
        let probe = fonts.layout_no_wrap("0".to_owned(), font.clone(), Color32::PLACEHOLDER);
        if let Some(c) = self.galley.as_ref().filter(|c| c.language == lang && c.wrap == wrap && Arc::ptr_eq(&c.probe, &probe)) {
            return c.galley.clone();
        }
        let mut job = highlight::layout_job(&self.source, lang, font, palette);
        job.wrap.max_width = wrap;
        let galley = fonts.layout_job(job);
        self.galley = Some(CachedGalley { language: lang, wrap, probe, galley: galley.clone() });
        galley
    }
}

#[derive(Default)]
struct Find {
    query: String,
    /// Index of the match selected last, in `find_matches` order.
    current: usize,
    focus_query: bool,
    /// Matches of `query` in the text of a revision, computed once per revision.
    #[allow(clippy::type_complexity)]
    matches: Option<(u64, String, Arc<[(usize, usize)]>)>,
}

impl Find {
    fn matches(&mut self, index: &TextIndex) -> Arc<[(usize, usize)]> {
        let stale = self.matches.as_ref().is_none_or(|(rev, query, _)| *rev != index.revision || *query != self.query);
        if stale {
            self.matches = Some((index.revision, self.query.clone(), find_matches(&index.source, &self.query).into()));
        }
        self.matches.as_ref().map(|(_, _, m)| m.clone()).unwrap_or_default()
    }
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
    /// Give the keyboard focus to the text: true for a click on an error, false for a find
    /// step, which keeps the focus in the query field.
    focus: bool,
}

/// Parameters of [`CodeEditor::show`] that come from the node.
pub struct Options<'a> {
    /// Identity of the editor: distinct per edited node, so that the caret is per node.
    pub id: Id,
    pub language: Language,
    pub diagnostics: &'a [Diagnostic],
    /// Smallest height of the text area (points): the editor fills its window even with few lines.
    pub min_height: f32,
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
            if g.focus {
                ui.memory_mut(|m| m.request_focus(id));
            }
            self.reveal = true;
        }
        self.index.update(text);
        let focused = ui.memory(|m| m.has_focus(id));
        if focused {
            let (caret, _) = selection(ui.ctx(), id, &self.index);
            let pair_deletable = is_pair_at(text, caret);
            for action in take_actions(ui, self.completion.is_some(), pair_deletable) {
                changed |= self.apply(ui.ctx(), id, text, action, lang);
            }
        }

        if self.find.is_some() {
            self.show_find(ui);
        }

        let font = FontId::monospace(FONT_SIZE);
        let line_count = self.index.line_count();
        let digit_width = ui.fonts_mut(|f| f.glyph_width(&font, '0'));
        let digits = line_count.to_string().len().max(3);
        let gutter_w = digits as f32 * digit_width + 2.0 * theme::CODE_GUTTER_PADDING;
        let palette = &highlight::Palette::DARK;
        let bg = ui.visuals().extreme_bg_color;
        let gutter_bg = ui.visuals().faint_bg_color;
        let diag_lines: Vec<usize> = opts.diagnostics.iter().filter_map(|d| d.line).collect();

        // One surface: the hollow field; the gutter is painted inside it.
        let frame = theme::frame_hollow().fill(bg).inner_margin(0);
        let index = &mut self.index;
        let min_height = opts.min_height;
        let inner = frame.show(ui, |ui| {
            let slot = ui.painter().add(Shape::Noop);
            // The left margin is that of the TextEdit's own frame: egui ignores `margin` once a
            // frame is given, which hid the start of every line under the gutter.
            let margin = egui::Margin { left: (gutter_w + theme::SPACE_S).ceil() as i8, right: theme::SPACE_M as i8, top: theme::SPACE_XS as i8, bottom: theme::SPACE_XS as i8 };
            let out = egui::TextEdit::multiline(text)
                .id(id)
                .font(font.clone())
                .frame(egui::Frame::NONE.inner_margin(margin))
                .desired_width(f32::INFINITY)
                .min_size(vec2(0.0, min_height))
                .desired_rows(line_count)
                .lock_focus(true)
                .layouter(&mut |ui, buf, wrap| {
                    index.update(buf.as_str());
                    ui.fonts_mut(|f| index.galley(f, lang, &font, palette, wrap))
                })
                .show(ui);
            (out, slot)
        });
        let (out, slot) = inner.inner;
        self.index.update(text);
        let typed = out.response.changed();
        changed |= typed;
        let galley = out.galley.clone();
        let origin = out.galley_pos;
        let area = out.response.rect;
        let caret_now = out.cursor_range.map(|r| self.index.byte_of_char(r.primary.index.0));
        let focused_now = ui.memory(|m| m.has_focus(id));

        // Current line and find matches, drawn under the text.
        let mut backdrop = Vec::new();
        if let Some(caret) = caret_now.filter(|_| focused_now) {
            let r = galley.pos_from_cursor(CCursor::new(self.index.char_of_byte(caret)));
            let y0 = origin.y + r.top();
            backdrop.push(Shape::rect_filled(
                Rect::from_min_max(pos2(area.left(), y0), pos2(area.right(), origin.y + r.bottom())),
                0.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 14),
            ));
        }
        let matches = self.find.as_mut().map(|f| f.matches(&self.index)).unwrap_or_default();
        for &(a, b) in matches.iter() {
            let ra = galley.pos_from_cursor(CCursor::new(self.index.char_of_byte(a)));
            let rb = galley.pos_from_cursor(CCursor::new(self.index.char_of_byte(b)));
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
        let caret_line = caret_now.filter(|_| focused_now).map(|c| self.index.line_of(c) + 1);
        let painter = ui.painter();
        let mut line_no = 1usize;
        let mut at_line_start = true;
        let mut line_rows: Vec<(usize, f32)> = Vec::new();
        for row in &galley.rows {
            let y = origin.y + row.pos.y;
            if at_line_start {
                let color = if caret_line == Some(line_no) { palette.text } else { theme::TEXT_SOFT };
                painter.text(
                    pos2(area.left() + gutter_w - theme::CODE_GUTTER_PADDING, y),
                    egui::Align2::RIGHT_TOP,
                    line_no.to_string(),
                    font.clone(),
                    color,
                );
                if diag_lines.contains(&line_no) {
                    let row_height = row.rect().height();
                    painter.circle_filled(pos2(area.left() + theme::CODE_GUTTER_PADDING / 2.0, y + row_height / 2.0), theme::CODE_MARKER_RADIUS, theme::ERROR);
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
            let (_, line_end_b) = self.index.line_span(line - 1);
            let start_b = self.index.byte_of_column(line, d.column);
            let end_b = span_end(text, start_b, line_end_b);
            let ra = galley.pos_from_cursor(CCursor::new(self.index.char_of_byte(start_b)));
            let rb = galley.pos_from_cursor(CCursor::new(self.index.char_of_byte(end_b)));
            if (ra.top() - rb.top()).abs() >= 1.0 {
                continue;
            }
            let (x0, x1) = (origin.x + ra.left(), (origin.x + rb.left()).max(origin.x + ra.left() + 4.0));
            let base = origin.y + ra.bottom() - theme::SPACE_2XS;
            let mut points = Vec::new();
            let mut x = x0;
            let mut up = false;
            while x < x1 {
                points.push(pos2(x, if up { base - theme::SPACE_2XS } else { base }));
                up = !up;
                x += theme::SPACE_2XS;
            }
            points.push(pos2(x1, base));
            painter.add(Shape::line(points, Stroke::new(theme::STROKE_ACCENT, theme::ERROR)));
            let hover = Rect::from_min_max(pos2(x0, origin.y + ra.top()), pos2(x1, base + 3.0));
            ui.interact(hover, id.with(("diagnostic", i)), Sense::hover()).on_hover_text(&d.message);
        }

        if self.reveal {
            self.reveal = false;
            if let Some(caret) = caret_now {
                let r = galley.pos_from_cursor(CCursor::new(self.index.char_of_byte(caret)));
                ui.scroll_to_rect(r.translate(origin.to_vec2()), Some(Align::Center));
            }
        }

        // Completion: opened while typing an identifier or by Ctrl+Space, refreshed each frame.
        if focused_now {
            if let Some(caret) = caret_now {
                self.refresh_completion(caret, lang, typed);
                if self.completion.is_some() {
                    let items = self.visible_items(caret, lang);
                    let selected = self.completion.as_ref().map_or(0, |c| c.selected);
                    if items.is_empty() {
                        self.completion = None;
                    } else {
                        let sel = selected.min(items.len() - 1);
                        let anchor = origin + galley.pos_from_cursor(CCursor::new(self.index.char_of_byte(caret))).left_bottom().to_vec2();
                        let mut accepted = None;
                        let bounds = ui.ctx().content_rect().shrink(theme::SPACE_L);
                        egui::Area::new(id.with("completion")).order(Order::Foreground).fixed_pos(anchor).constrain_to(bounds).show(ui.ctx(), |ui| {
                            theme::frame_popup().show(ui, |ui| {
                                // Two columns: the candidates, then their kind, aligned.
                                egui::Grid::new(id.with("completion-grid")).num_columns(2).spacing([theme::SPACE_L, theme::SPACE_2XS]).show(ui, |ui| {
                                    for (i, item) in items.iter().take(POPUP_ROWS).enumerate() {
                                        let label = RichText::new(item.label).monospace();
                                        if ui.selectable_label(i == sel, label).clicked() {
                                            accepted = Some(i);
                                        }
                                        ui.label(RichText::new(kind_name(item.kind)).size(theme::TEXT_SMALL).color(theme::TEXT_SOFT));
                                        ui.end_row();
                                    }
                                });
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
        self.index.update(text);
        for d in diagnostics {
            let color = theme::ERROR_TEXT;
            match d.line {
                Some(line) => {
                    let target = self.index.byte_of_column(line.clamp(1, self.index.line_count()), d.column);
                    // A located error whose report carried no message: the code of the line tells
                    // at least what is at fault, instead of a bare position.
                    let message = if d.message.is_empty() { text.lines().nth(line.saturating_sub(1)).unwrap_or_default().trim() } else { d.message.as_str() };
                    let label = egui::Label::new(RichText::new(format!("{line}:{}  {message}", d.column)).monospace().color(color))
                        .sense(Sense::click())
                        .wrap();
                    if ui.add(label).on_hover_text(projekt_i18n::t!("panel.code.goto")).clicked() {
                        self.goto = Some(Goto { start: target, end: target, focus: true });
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
    fn refresh_completion(&mut self, caret: usize, lang: Language, typed: bool) {
        let (_, prefix) = completion::word_before(&self.index.source, caret);
        if let Some(c) = self.completion.as_mut() {
            if prefix.is_empty() && !c.forced {
                self.completion = None;
            }
        } else if typed && !prefix.is_empty() && !self.visible_items(caret, lang).is_empty() {
            self.completion = Some(Completion::default());
        }
    }

    /// Candidates matching the identifier before `caret` in the indexed text.
    fn visible_items(&mut self, caret: usize, lang: Language) -> Arc<[Item]> {
        let revision = self.index.revision;
        if let Some(c) = self.candidates.as_ref().filter(|c| c.revision == revision && c.caret == caret && c.language == lang) {
            return c.items.clone();
        }
        let (_, prefix) = completion::word_before(&self.index.source, caret);
        let all = completion::candidates(lang);
        let items: Arc<[Item]> = completion::filter(&all, prefix).into_iter().copied().collect();
        self.candidates = Some(Candidates { revision, caret, language: lang, items: items.clone() });
        items
    }

    /// Replaces the prefix before the caret by the candidate `index` of the popup.
    fn accept(&mut self, ctx: &egui::Context, id: Id, text: &mut String, lang: Language, index: usize) -> bool {
        self.index.update(text);
        let (caret, _) = selection(ctx, id, &self.index);
        let items = self.visible_items(caret, lang);
        self.completion = None;
        let Some(item) = items.get(index) else { return false };
        let (start, _) = completion::word_before(text, caret);
        text.replace_range(start..caret, item.label);
        set_selection(ctx, id, text, start + item.label.len(), start + item.label.len());
        true
    }

    fn apply(&mut self, ctx: &egui::Context, id: Id, text: &mut String, action: Action, lang: Language) -> bool {
        self.index.update(text);
        let (caret, (start, end)) = selection(ctx, id, &self.index);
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
                let n = self.visible_items(caret, lang).len();
                if let Some(c) = self.completion.as_mut() {
                    let last = n.saturating_sub(1) as isize;
                    c.selected = (c.selected as isize + delta).clamp(0, last) as usize;
                }
                false
            }
            Action::CompleteAccept => {
                let index = self.completion.as_ref().map_or(0, |c| c.selected);
                if self.visible_items(caret, lang).is_empty() {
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
                let (range, insert, (a, b)) = bracket_edit(text, caret, start, end, c);
                let changed = !(range.is_empty() && insert.is_empty());
                text.replace_range(range, &insert);
                set_selection(ctx, id, text, a, b);
                changed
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
    fn show_find(&mut self, ui: &mut Ui) {
        let Some(find) = self.find.as_mut() else { return };
        let matches = find.matches(&self.index);
        let mut step: Option<usize> = None;
        let mut close = false;
        ui.horizontal(|ui| {
            ui.label(projekt_i18n::t!("panel.code.find.label"));
            let r = ui.add(egui::TextEdit::singleline(&mut find.query).margin(theme::FIELD_MARGIN).desired_width(theme::DIALOG_FIELD_WIDTH));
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
            if crate::theme::icon_button(ui, egui_phosphor::regular::X, &projekt_i18n::t!("panel.code.find.close")).clicked() {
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
            self.goto = Some(Goto { start: a, end: b, focus: false });
            // Enter and the buttons take the focus away from the query field: give it back, so
            // that the next Enter steps again instead of reaching the shader text.
            find.focus_query = true;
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

/// Edit made by typing the bracket `c` with the selection `start..end` (the caret at `caret`):
/// the range of the text it replaces, the text that replaces it, and the selection after it.
/// An opening bracket wraps the selection, a closing one replaces it, and a closing bracket
/// typed before the same one steps over it.
fn bracket_edit(text: &str, caret: usize, start: usize, end: usize, c: char) -> (Range<usize>, String, (usize, usize)) {
    let len = c.len_utf8();
    if let Some(close) = closer(c).filter(|_| start != end) {
        let inner = &text[start..end];
        let insert = format!("{c}{inner}{close}");
        return (start..end, insert, (start + len, start + len + inner.len()));
    }
    if start != end {
        return (start..end, c.to_string(), (start + len, start + len));
    }
    if closer(c).is_none() && text[caret..].starts_with(c) {
        return (caret..caret, String::new(), (caret + len, caret + len));
    }
    let next = text[caret..].chars().next();
    match closer(c) {
        Some(close) if next.is_none_or(|n| n.is_whitespace() || BRACKETS.contains(n)) => {
            (caret..caret, format!("{c}{close}"), (caret + 1, caret + 1))
        }
        _ => (caret..caret, c.to_string(), (caret + len, caret + len)),
    }
}

/// True if the caret sits between an opening bracket and its closing one.
fn is_pair_at(text: &str, caret: usize) -> bool {
    let prev = text[..caret].chars().next_back();
    let next = text[caret..].chars().next();
    matches!((prev, next), (Some(p), Some(n)) if closer(p) == Some(n))
}

/// Selection of the editor as byte offsets: `(caret, (start, end))`. Without state, the end
/// of the text.
fn selection(ctx: &egui::Context, id: Id, index: &TextIndex) -> (usize, (usize, usize)) {
    let range = TextEditState::load(ctx, id).and_then(|s| s.cursor.char_range());
    match range {
        Some(r) => {
            let [lo, hi] = r.sorted_cursors();
            let (a, b) = (index.byte_of_char(lo.index.0), index.byte_of_char(hi.index.0));
            (index.byte_of_char(r.primary.index.0), (a, b))
        }
        None => (index.source.len(), (index.source.len(), index.source.len())),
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

    /// Runs one frame of a code editor on `text`, with the given input events.
    fn frame(ctx: &egui::Context, editor: &mut CodeEditor, text: &mut String, id: Id, events: Vec<egui::Event>) {
        let input = egui::RawInput { events, ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            let opts = Options { id, language: Language::Wgsl, diagnostics: &[], min_height: 0.0 };
            editor.show(ui, text, &opts);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn find_steps_keep_the_focus_in_the_query_field() {
        let ctx = egui::Context::default();
        let id = Id::unique("code");
        let mut text = String::from("let a = 1;\nlet b = a + a;\n");
        let mut editor = CodeEditor { find: Some(Find { query: "a".into(), focus_query: true, ..Default::default() }), ..Default::default() };
        frame(&ctx, &mut editor, &mut text, id, vec![]);
        let query = ctx.memory(|m| m.focused()).expect("the query field has the focus");
        assert_ne!(query, id);
        let enter = egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
        for _ in 0..2 {
            frame(&ctx, &mut editor, &mut text, id, vec![enter.clone()]);
            frame(&ctx, &mut editor, &mut text, id, vec![]);
            assert_eq!(ctx.memory(|m| m.focused()), Some(query));
        }
        assert_eq!(text, "let a = 1;\nlet b = a + a;\n");
        assert_eq!(editor.find.as_ref().map(|f| f.current), Some(2));
    }

    #[test]
    fn pairs_are_detected_around_the_caret() {
        assert!(is_pair_at("f()", 2));
        assert!(is_pair_at("[]", 1));
        assert!(!is_pair_at("(x)", 2));
        assert!(!is_pair_at("(", 1));
    }

    /// Applies a bracket edit to `text` as `apply` does, returns the new text and selection.
    fn typed(text: &str, caret: usize, start: usize, end: usize, c: char) -> (String, (usize, usize)) {
        let (range, insert, sel) = bracket_edit(text, caret, start, end, c);
        let mut out = text.to_string();
        out.replace_range(range, &insert);
        (out, sel)
    }

    #[test]
    fn closing_bracket_over_a_selection_replaces_it() {
        // "a b" with `b` selected, the caret after it: typing `]` replaces `b`.
        let (text, sel) = typed("a b", 3, 2, 3, ']');
        assert_eq!(text, "a ]");
        assert_eq!(sel, (3, 3));
        // Same with a non-ASCII selection, the byte offsets must follow the characters.
        let (text, sel) = typed("é(x)", 4, 3, 4, ')');
        assert_eq!(text, "é())");
        assert_eq!(sel, (4, 4));
    }

    #[test]
    fn opening_bracket_over_a_selection_wraps_it() {
        let (text, sel) = typed("a b", 3, 2, 3, '(');
        assert_eq!(text, "a (b)");
        assert_eq!(sel, (3, 4));
    }

    #[test]
    fn closing_bracket_before_the_same_one_steps_over_it() {
        let (text, sel) = typed("f()", 2, 2, 2, ')');
        assert_eq!(text, "f()");
        assert_eq!(sel, (3, 3));
        // Without a selection, an opening bracket before a word inserts only itself.
        let (text, _) = typed("ab", 1, 1, 1, '(');
        assert_eq!(text, "a(b");
    }

    #[test]
    fn text_index_maps_characters_lines_and_columns() {
        let mut index = TextIndex::default();
        index.update("aé=1\nb");
        assert_eq!(index.line_count(), 2);
        assert_eq!(index.line_span(0), (0, 5));
        assert_eq!(index.line_span(1), (6, 7));
        // `=` is the third character, at byte 3 after the two-byte accented e.
        assert_eq!(index.byte_of_column(1, 3), 3);
        assert_eq!(index.char_of_byte(3), 2);
        assert_eq!(index.byte_of_char(2), 3);
        assert_eq!(index.line_of(6), 1);
        // A column past the end of its line stops at the line end.
        assert_eq!(index.byte_of_column(1, 99), 5);
        assert_eq!(index.byte_of_column(2, 1), 6);
        assert_eq!(index.byte_of_char(99), 7);
    }

    #[test]
    fn galley_and_candidates_are_reused_until_the_text_changes() {
        let ctx = egui::Context::default();
        let mut editor = CodeEditor::default();
        let font = FontId::monospace(FONT_SIZE);
        let frame = |editor: &mut CodeEditor, text: &str| {
            let mut out = None;
            let mut output = ctx.run_ui(Default::default(), |ui| {
                editor.index.update(text);
                let galley = ui.fonts_mut(|f| editor.index.galley(f, Language::Wgsl, &font, &highlight::Palette::DARK, f32::INFINITY));
                out = Some((galley, editor.visible_items(text.len(), Language::Wgsl)));
            });
            // No renderer here: the font atlas uploads are dropped on purpose.
            output.textures_delta.clear();
            out.unwrap()
        };
        let (galley, items) = frame(&mut editor, "let x = tex");
        let (same_galley, same_items) = frame(&mut editor, "let x = tex");
        assert!(Arc::ptr_eq(&galley, &same_galley));
        assert!(Arc::ptr_eq(&items, &same_items));
        let (new_galley, new_items) = frame(&mut editor, "let x = vec");
        assert_eq!(new_galley.text(), "let x = vec");
        assert!(new_items.iter().all(|i| i.label.starts_with("vec")));
    }

    #[test]
    fn text_index_is_rebuilt_only_when_the_text_changes() {
        let mut index = TextIndex::default();
        index.update("ab");
        let revision = index.revision;
        index.update("ab");
        assert_eq!(index.revision, revision);
        index.update("abc");
        assert!(index.revision > revision);
    }
}
