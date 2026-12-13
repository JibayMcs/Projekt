//! Drawing and playing one widget of a panel.
//!
//! [`resolve`] reads what a widget drives from the graph and the engine; [`draw`] paints it and
//! returns what the user did as an [`Outcome`], which the window turns into commands. Nothing
//! here writes to the graph.

use std::cell::RefCell;
use std::collections::HashMap;

use egui::{Align2, Color32, FontId, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use projekt_engine::Engine;
use projekt_engine::cues::CueStatus;
use projekt_graph::{Graph, NodeId, ParamKind, ParamValue, PresetId, TargetStatus, Widget, WidgetId, WidgetKind, WidgetTarget, registry};
use projekt_i18n::t;

use super::values;
use crate::theme;

/// Accent of the panels (the identity colour of the project), for the widgets without a colour.
pub const ACCENT: Color32 = Color32::from_rgb(0xE6, 0x4D, 0xB3);
/// Background of the panels.
pub const BACKGROUND: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x10);

/// The parameter a control drives, read from the graph.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamInfo {
    pub node: NodeId,
    pub param: String,
    pub component: Option<u8>,
    pub kind: ParamKind,
    pub range: (f32, f32),
    /// Value in the graph.
    pub value: ParamValue,
    /// Value shown: the modulated one while a channel drives the parameter.
    pub shown: ParamValue,
    /// A channel drives the parameter: the widget only shows it.
    pub bound: bool,
    /// "Node: setting", the default caption.
    pub title: String,
}

/// What a widget drives, as it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    pub status: TargetStatus,
    pub param: Option<ParamInfo>,
    /// Name of the preset of a pad.
    pub preset: Option<String>,
    /// Id of the preset of a pad (for its stable colour).
    pub preset_id: Option<PresetId>,
}

/// Reads the target of `w`.
pub fn resolve(g: &Graph, engine: Option<&Engine>, w: &Widget) -> Resolved {
    let status = g.widget_target_status(w);
    let mut r = Resolved { status, param: None, preset: None, preset_id: None };
    match (&w.target, status) {
        (Some(WidgetTarget::Param { node, param, component }), TargetStatus::Present) => {
            let Some(n) = g.node(*node) else { return r };
            let def = registry().get(&n.kind).and_then(|k| k.param(param));
            let value = n.params.get(param).cloned().or_else(|| def.map(|d| d.default.clone()));
            let Some(value) = value else { return r };
            let bound = crate::binding::is_bound(&n.bindings, param);
            let shown = if bound { engine.and_then(|e| e.bound_value(*node, param)).cloned().unwrap_or_else(|| value.clone()) } else { value.clone() };
            let label = def.map_or_else(|| param.clone(), |d| d.label.clone());
            r.param = Some(ParamInfo {
                node: *node,
                param: param.clone(),
                component: *component,
                kind: value.kind(),
                range: def.map_or((0.0, 1.0), values::range_of),
                value,
                shown,
                bound,
                title: format!("{}: {label}", n.name),
            });
        }
        (Some(WidgetTarget::Preset { preset }), TargetStatus::Present) => {
            r.preset = g.show().preset(*preset).map(|p| p.name.clone());
            r.preset_id = r.preset.is_some().then_some(*preset);
        }
        _ => {}
    }
    r
}

/// Whether a widget can be played now, and if not why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usability {
    Ready,
    /// The target was removed.
    Missing,
    /// The widget needs a target and has none.
    NoTarget,
    /// A channel drives the parameter.
    Bound,
}

/// True if the widget drives a parameter.
pub fn drives_param(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::Fader | WidgetKind::FaderHorizontal | WidgetKind::Knob | WidgetKind::Button | WidgetKind::Toggle | WidgetKind::Xy)
}

/// What stops the widget from being played (pure: from its kind, the status of its target and
/// whether a channel drives its parameter).
pub fn usability(kind: WidgetKind, status: TargetStatus, bound: bool) -> Usability {
    let needs_target = drives_param(kind) || kind == WidgetKind::PresetPad;
    match status {
        TargetStatus::Missing => Usability::Missing,
        TargetStatus::None if needs_target => Usability::NoTarget,
        _ if bound => Usability::Bound,
        _ => Usability::Ready,
    }
}

/// Usability of a resolved widget.
pub fn usability_of(w: &Widget, r: &Resolved) -> Usability {
    usability(w.kind, r.status, r.param.as_ref().is_some_and(|p| p.bound))
}

/// Tooltip explaining why a widget cannot be played.
pub fn why_not(u: Usability) -> Option<String> {
    match u {
        Usability::Ready => None,
        Usability::Missing => Some(t!("panels.widget.target_missing")),
        Usability::NoTarget => Some(t!("panels.widget.no_target")),
        Usability::Bound => Some(t!("panels.widget.bound")),
    }
}

/// Name of a widget: its label when filled, else the name of what it drives (the preset, or the
/// setting without the node name). Never both.
pub fn caption(w: &Widget, r: &Resolved) -> String {
    if !w.label.trim().is_empty() {
        return w.label.trim().to_string();
    }
    match w.kind {
        WidgetKind::CueGo => t!("panels.default.go"),
        WidgetKind::CueBack => t!("panels.default.back"),
        WidgetKind::Label => String::new(),
        _ => r.preset.clone().or_else(|| r.param.as_ref().map(|p| p.title.clone())).unwrap_or_else(|| t!("panels.default.unbound")),
    }
}

/// Stable colour of a preset: a hue derived from its id (golden ratio steps, so neighbours
/// differ), the same wherever the preset appears.
pub fn preset_color(id: PresetId) -> Color32 {
    let hue = (id.0 as f32 * 0.381_966).fract();
    egui::ecolor::Hsva::new(hue, 0.55, 0.5, 1.0).into()
}

/// Colour of a widget: its own when fixed; a pad without one takes the stable colour of its
/// preset (the same as everywhere else this preset appears).
pub fn accent_of(w: &Widget, r: &Resolved) -> Color32 {
    match (w.color, r.preset_id) {
        (Some(c), _) => Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]),
        (None, Some(id)) if w.kind == WidgetKind::PresetPad => preset_color(id),
        _ => ACCENT,
    }
}

/// Smallest font size (points) a label is shrunk to before it wraps.
pub const MIN_FONT: f32 = 9.5;

/// A label fitted to a width.
#[derive(Debug, Clone, PartialEq)]
pub struct Fitted {
    /// Text, lines separated by `\n`.
    pub text: String,
    pub size: f32,
    pub lines: usize,
    /// Cut with an ellipsis (the full name goes to the hover text).
    pub truncated: bool,
}

/// Fits `text` in `width`: shrinks from `ideal` down to `min` on one line, then wraps on up to
/// `max_lines` lines (largest size that fits), and only as a last resort truncates. `measure`
/// gives the width of a text at a font size.
pub fn fit_label(text: &str, width: f32, ideal: f32, min: f32, max_lines: usize, measure: &dyn Fn(&str, f32) -> f32) -> Fitted {
    let text = text.trim();
    let min = min.min(ideal);
    let one = |size: f32| Fitted { text: text.to_string(), size, lines: 1, truncated: false };
    let full = measure(text, ideal);
    if full <= width {
        return one(ideal);
    }
    let shrunk = (ideal * width / full).floor().max(0.0);
    if shrunk >= min {
        return one(shrunk);
    }
    if max_lines >= 2 {
        let lines = wrap_two(text, ideal, measure);
        let mut size = ideal;
        while size >= min {
            if lines.iter().all(|l| measure(l, size) <= width) {
                return Fitted { text: lines.join("\n"), size, lines: lines.len(), truncated: false };
            }
            size -= 0.5;
        }
        // Still too wide: truncate the longest line at the minimum size.
        let cut: Vec<String> = lines.iter().map(|l| truncate_to(l, width, min, measure)).collect();
        return Fitted { truncated: cut != lines, text: cut.join("\n"), size: min, lines: cut.len() };
    }
    let cut = truncate_to(text, width, min, measure);
    Fitted { truncated: cut != text, text: cut, size: min, lines: 1 }
}

/// Most fits kept by [`fit_label_cached`]; the cache is emptied when it is full.
const FIT_CACHE_MAX: usize = 512;

/// Key of a cached fit: the text and the sizes asked, the widths and heights as their bits.
#[derive(Hash, PartialEq, Eq)]
struct FitKey {
    text: String,
    width: u32,
    height: u32,
    ideal: u32,
    min: u32,
    max_lines: usize,
}

thread_local! {
    static FIT_CACHE: RefCell<HashMap<FitKey, Fitted>> = RefCell::new(HashMap::new());
}

/// [`fit_label`] remembered by (text, width, height, sizes, lines): a caption is measured once and
/// not again at each frame. `height`: height of the box the caller draws the text in (part of the
/// key, as it decides how many lines the caller allows).
pub fn fit_label_cached(text: &str, width: f32, height: f32, ideal: f32, min: f32, max_lines: usize, measure: &dyn Fn(&str, f32) -> f32) -> Fitted {
    let key = FitKey { text: text.to_string(), width: width.to_bits(), height: height.to_bits(), ideal: ideal.to_bits(), min: min.to_bits(), max_lines };
    FIT_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(found) = cache.get(&key) {
            return found.clone();
        }
        let fitted = fit_label(text, width, ideal, min, max_lines, measure);
        if cache.len() >= FIT_CACHE_MAX {
            cache.clear();
        }
        cache.insert(key, fitted.clone());
        fitted
    })
}

/// Splits `text` in two lines, at the space that balances them best (one line when it has no
/// space).
fn wrap_two(text: &str, size: f32, measure: &dyn Fn(&str, f32) -> f32) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let spaces: Vec<usize> = chars.iter().enumerate().filter(|(_, c)| c.is_whitespace()).map(|(i, _)| i).collect();
    let split = |i: usize, skip: usize| (chars[..i].iter().collect::<String>(), chars[i + skip..].iter().collect::<String>());
    let best = spaces.iter().map(|&i| split(i, 1)).min_by(|a, b| {
        let wa = measure(&a.0, size).max(measure(&a.1, size));
        let wb = measure(&b.0, size).max(measure(&b.1, size));
        wa.total_cmp(&wb)
    });
    // A single word is never cut in the middle: it stays on one line (and may be truncated).
    let (a, b) = best.unwrap_or_else(|| (text.to_string(), String::new()));
    if b.is_empty() { vec![a] } else { vec![a, b] }
}

/// `text` cut with an ellipsis until it fits `width` at `size`.
fn truncate_to(text: &str, width: f32, size: f32, measure: &dyn Fn(&str, f32) -> f32) -> String {
    let n = text.chars().count();
    (1..=n).rev().map(|k| theme::truncate(text, k)).find(|s| measure(s, size) <= width).unwrap_or_else(|| "\u{2026}".to_string())
}

/// Texts of a GO or back button.
#[derive(Debug, Clone, PartialEq)]
pub struct CueTexts {
    /// The cue the button leads to (or why there is none).
    pub name: String,
    /// "2 / 4" when a cue is current, "Ready" before the first one.
    pub position: Option<String>,
}

/// What GO (next cue) or back (previous cue) shows, from the current cue and the names of the
/// cues. Never a bare "-/4".
pub fn cue_texts(go: bool, current: Option<usize>, names: &[String]) -> CueTexts {
    if names.is_empty() {
        return CueTexts { name: t!("panels.widget.cue_empty"), position: None };
    }
    let target = if go { Some(current.map_or(0, |c| c + 1)) } else { current.and_then(|c| c.checked_sub(1)) };
    let name = match target.and_then(|i| names.get(i)) {
        Some(n) => n.clone(),
        None if go => t!("panels.widget.cue_end"),
        None => t!("panels.widget.cue_start"),
    };
    let position = Some(match current {
        Some(i) => t!("panels.widget.cue_position", n = i + 1, count = names.len()),
        None => t!("panels.widget.cue_ready"),
    });
    CueTexts { name, position }
}

/// Title of a GO or back button: its glyph and the widget's own name, fitted to `area` as
/// [`face_label`] would; the bare glyph only when the name does not fit even at the smallest size.
pub fn cue_button_title(glyph: &str, caption: &str, area: Rect, size: f32, measure: &dyn Fn(&str, f32) -> f32) -> String {
    let title = format!("{glyph} {caption}");
    let (width, ideal, lines) = face_fit(area, size);
    if fit_label_cached(&title, width, area.height(), ideal, MIN_FONT, lines, measure).truncated { glyph.to_string() } else { title }
}

/// Legend kept on a widget whose target is gone or not chosen, next to the warning: its caption,
/// for the widgets that write it on their face (the others keep it in their header).
pub fn missing_legend(w: &Widget, r: &Resolved) -> Option<String> {
    let on_face = matches!(w.kind, WidgetKind::Button | WidgetKind::Toggle | WidgetKind::PresetPad);
    let legend = caption(w, r);
    (on_face && !legend.is_empty()).then_some(legend)
}

/// How a widget is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Plays: reacts to the pointer.
    Play,
    /// Shows only (edit mode: the window handles the pointer).
    Display,
}

/// What the user did with a widget this frame.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    None,
    /// A new value of the parameter (a drag, a toggle): grouped by gesture.
    Set(ParamValue),
    /// A momentary button went down with this value.
    Press(ParamValue),
    /// A momentary button was released with this value.
    Release(ParamValue),
    /// A pad, GO or back was clicked.
    Fire,
}

/// What the window gives a widget to draw.
pub struct Draw<'a> {
    pub w: &'a Widget,
    pub r: &'a Resolved,
    pub mode: Mode,
    /// A pad that lights up (its preset is fading in).
    pub lit: bool,
    /// State of the cue list, for GO and back.
    pub cues: CueStatus,
    /// Names of the cues (label, else preset), for GO and back.
    pub cue_names: &'a [String],
    /// Shift held: fine adjustment.
    pub fine: bool,
}

/// Points of an arc, from angle `a0` to `a1` (radians).
fn arc(center: Pos2, radius: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let steps = 32;
    (0..=steps)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / steps as f32;
            center + vec2(a.cos(), a.sin()) * radius
        })
        .collect()
}

/// Draws a widget in `rect`; returns what the user did and the response of the area.
pub fn draw(ui: &mut Ui, rect: Rect, d: &Draw, held: &mut Option<WidgetId>) -> (Outcome, Response) {
    let (w, r) = (d.w, d.r);
    let usable = usability_of(w, r);
    let play = d.mode == Mode::Play && usable == Usability::Ready;
    let sense = if play { Sense::click_and_drag() } else { Sense::hover() };
    let id = egui::Id::unique(("panel-widget", w.id.0));
    let resp = ui.interact(rect, id, sense);
    // One tooltip: the reason why the widget is unavailable, then the full label when it is cut.
    let reason = if d.mode == Mode::Play { why_not(usable) } else { None };

    let accent = accent_of(w, r);
    let ok = usable == Usability::Ready || usable == Usability::Bound && d.mode == Mode::Play;
    let dim = |c: Color32| {
        if usable == Usability::Ready || w.kind == WidgetKind::Label { c } else { c.gamma_multiply(0.5) }
    };
    let p = ui.painter_at(rect);
    let size = (rect.width().min(rect.height()) * 0.2).clamp(12.0, 22.0);
    let hovered = play && resp.hovered();
    if w.kind != WidgetKind::Label {
        let bg = if d.lit {
            accent.gamma_multiply(0.35)
        } else if hovered {
            Color32::from_rgb(44, 46, 54)
        } else {
            theme::BACKGROUND_NODE
        };
        p.rect_filled(rect, 8.0, dim(bg));
        let border = if d.lit { accent } else { theme::BORDER_NODE };
        p.rect_stroke(rect, 8.0, Stroke::new(if d.lit { 2.0 } else { 1.0 }, dim(border)), StrokeKind::Inside);
    }
    let caption = caption(w, r);
    let text_color = dim(theme::TEXT);
    let measure = |text: &str, size: f32| p.layout_no_wrap(text.to_string(), FontId::proportional(size), Color32::WHITE).size().x;
    let mut tip: Option<String> = None;
    // Widgets that carry their name in a header (the others write it on their face).
    let headed = matches!(w.kind, WidgetKind::Fader | WidgetKind::Knob | WidgetKind::Xy);
    let horizontal = w.kind == WidgetKind::FaderHorizontal;
    let link_room = if usable == Usability::Bound { size } else { 0.0 };
    let mut caption_height = 0.0;
    if (headed || horizontal) && !caption.is_empty() {
        let value_room = if horizontal { value_width(&measure, r.param.as_ref(), size) + 8.0 } else { 0.0 };
        let width = (rect.width() - 12.0 - link_room - value_room).max(8.0);
        let ideal = header_size(size);
        let lines = if horizontal || rect.height() < 70.0 { 1 } else { 2 };
        let f = fit_label_cached(&caption, width, rect.height(), ideal, MIN_FONT, lines, &measure);
        if f.truncated {
            tip = Some(caption.clone());
        }
        let anchor = if horizontal { Align2::LEFT_TOP } else { Align2::CENTER_TOP };
        let at = if horizontal { rect.left_top() + vec2(8.0, 6.0) } else { rect.center_top() + vec2(0.0, 6.0) };
        p.text(at, anchor, &f.text, FontId::proportional(f.size), dim(theme::TEXT_SOFT));
        caption_height = f.size * 1.2 * f.lines as f32 + 10.0;
    }
    if usable == Usability::Bound {
        p.text(rect.right_top() + vec2(-6.0, 4.0), Align2::RIGHT_TOP, egui_phosphor::regular::LINK, FontId::proportional(size * 0.8), theme::MODULATION);
    }
    // A horizontal fader writes its value on the row of its label, to the right.
    let value_row = if horizontal { 0.0 } else { size + 6.0 };
    let body = Rect::from_min_max(rect.min + vec2(8.0, caption_height), rect.max - vec2(8.0, 6.0));

    let legend = missing_legend(w, r);
    let mut out = Outcome::None;
    let info = r.param.as_ref();
    let fine = d.fine;
    match w.kind {
        WidgetKind::Fader | WidgetKind::FaderHorizontal => {
            let vertical = w.kind == WidgetKind::Fader;
            let Some(info) = info else {
                return finish(draw_missing(&p, &measure, rect, usable, size, legend.as_deref(), &mut tip), resp, reason, tip);
            };
            let (min, max) = info.range;
            let x = values::scalar(&info.shown, info.component).unwrap_or(min);
            let t = values::to_unit(x, min, max);
            let area = Rect::from_min_max(body.min, body.max - vec2(0.0, value_row));
            let (start, len) = if vertical { (area.top() + 8.0, (area.height() - 16.0).max(1.0)) } else { (area.left() + 8.0, (area.width() - 16.0).max(1.0)) };
            let new_t = if play && (resp.dragged() || resp.drag_started() || resp.clicked()) {
                let pointer = resp.interact_pointer_pos();
                if fine {
                    let delta = if vertical { resp.drag_delta().y } else { resp.drag_delta().x };
                    Some(values::dragged_unit(t, delta, len, vertical, true))
                } else {
                    pointer.map(|q| values::line_unit(if vertical { q.y } else { q.x }, start, len, vertical))
                }
            } else {
                None
            };
            let shown_t = new_t.unwrap_or(t);
            let (groove, filled, thumb) = if vertical {
                let cx = area.center().x;
                let y = start + (1.0 - shown_t) * len;
                (
                    Rect::from_min_max(pos2(cx - 4.0, start), pos2(cx + 4.0, start + len)),
                    Rect::from_min_max(pos2(cx - 4.0, y), pos2(cx + 4.0, start + len)),
                    Rect::from_center_size(pos2(cx, y), vec2((area.width() * 0.6).clamp(20.0, 56.0), 14.0)),
                )
            } else {
                let cy = area.center().y;
                let x = start + shown_t * len;
                (
                    Rect::from_min_max(pos2(start, cy - 4.0), pos2(start + len, cy + 4.0)),
                    Rect::from_min_max(pos2(start, cy - 4.0), pos2(x, cy + 4.0)),
                    Rect::from_center_size(pos2(x, cy), vec2(14.0, (area.height() * 0.6).clamp(20.0, 56.0))),
                )
            };
            p.rect_filled(groove, 4.0, theme::BACKGROUND_HOLLOW);
            p.rect_filled(filled, 4.0, dim(accent));
            p.rect_filled(thumb, 4.0, dim(theme::TEXT_HEADER));
            p.rect_stroke(thumb, 4.0, Stroke::new(2.0, dim(accent)), StrokeKind::Inside);
            let text = fmt_value(info, new_t.map(|t| values::from_unit(t, min, max)));
            if vertical {
                value_text(&p, rect, size, &text, ok);
            } else {
                let color = if ok { theme::TEXT_HEADER } else { theme::TEXT_SOFT };
                p.text(rect.right_top() + vec2(-8.0 - link_room, 6.0), Align2::RIGHT_TOP, text, FontId::monospace(size), color);
            }
            if let Some(t) = new_t
                && let Some(v) = values::with_scalar(&info.value, info.component, values::from_unit(t, min, max))
                && v != info.value
            {
                out = Outcome::Set(v);
            }
        }
        WidgetKind::Knob => {
            let Some(info) = info else {
                return finish(draw_missing(&p, &measure, rect, usable, size, legend.as_deref(), &mut tip), resp, reason, tip);
            };
            let (min, max) = info.range;
            let x = values::scalar(&info.shown, info.component).unwrap_or(min);
            let t = values::to_unit(x, min, max);
            let area = Rect::from_min_max(body.min, body.max - vec2(0.0, value_row));
            let new_t = (play && resp.dragged()).then(|| values::knob_unit(t, resp.drag_delta(), fine));
            let shown_t = new_t.unwrap_or(t);
            let radius = (area.width().min(area.height()) / 2.0 - 4.0).max(6.0);
            let center = area.center();
            let thickness = (radius * 0.22).clamp(3.0, 10.0);
            let (a0, a1) = (values::KNOB_START, values::KNOB_START + values::KNOB_SWEEP);
            p.add(Shape::line(arc(center, radius, a0, a1), Stroke::new(thickness, theme::BACKGROUND_HOLLOW)));
            if shown_t > 0.0 {
                p.add(Shape::line(arc(center, radius, a0, values::knob_angle(shown_t)), Stroke::new(thickness, dim(accent))));
            }
            let a = values::knob_angle(shown_t);
            let dir = vec2(a.cos(), a.sin());
            p.line_segment([center + dir * radius * 0.25, center + dir * radius * 0.8], Stroke::new(3.0, dim(theme::TEXT_HEADER)));
            value_text(&p, rect, size, &fmt_value(info, new_t.map(|t| values::from_unit(t, min, max))), ok);
            if let Some(t) = new_t
                && let Some(v) = values::with_scalar(&info.value, info.component, values::from_unit(t, min, max))
                && v != info.value
            {
                out = Outcome::Set(v);
            }
        }
        WidgetKind::Xy => {
            let Some(info) = info else {
                return finish(draw_missing(&p, &measure, rect, usable, size, legend.as_deref(), &mut tip), resp, reason, tip);
            };
            let (min, max) = info.range;
            let v = values::xy(&info.shown).unwrap_or([min, min]);
            let t = [values::to_unit(v[0], min, max), values::to_unit(v[1], min, max)];
            let pad = Rect::from_min_max(body.min, body.max - vec2(0.0, value_row));
            let new_t = if play && (resp.dragged() || resp.drag_started() || resp.clicked()) {
                if fine { Some(values::xy_dragged(t, resp.drag_delta(), pad, true)) } else { resp.interact_pointer_pos().map(|q| values::xy_unit(q, pad)) }
            } else {
                None
            };
            let shown_t = new_t.unwrap_or(t);
            p.rect_filled(pad, 4.0, theme::BACKGROUND_HOLLOW);
            p.rect_stroke(pad, 4.0, Stroke::new(1.0, theme::BORDER), StrokeKind::Inside);
            let dot = values::xy_point(shown_t, pad);
            let line = Stroke::new(1.0, dim(accent).gamma_multiply(0.6));
            p.line_segment([pos2(pad.left(), dot.y), pos2(pad.right(), dot.y)], line);
            p.line_segment([pos2(dot.x, pad.top()), pos2(dot.x, pad.bottom())], line);
            p.circle_filled(dot, 9.0, dim(accent));
            p.circle_stroke(dot, 9.0, Stroke::new(2.0, dim(theme::TEXT_HEADER)));
            let xy = [values::from_unit(shown_t[0], min, max), values::from_unit(shown_t[1], min, max)];
            value_text(&p, rect, size, &format!("{}, {}", theme::format_value(xy[0]), theme::format_value(xy[1])), ok);
            if let Some(t) = new_t
                && let Some(v) = values::with_xy(&info.value, [values::from_unit(t[0], min, max), values::from_unit(t[1], min, max)])
                && v != info.value
            {
                out = Outcome::Set(v);
            }
        }
        WidgetKind::Button | WidgetKind::Toggle => {
            let Some(info) = info else {
                return finish(draw_missing(&p, &measure, rect, usable, size, legend.as_deref(), &mut tip), resp, reason, tip);
            };
            let on = values::scalar(&info.shown, info.component).is_some_and(|x| x >= 0.5);
            let pressed = play && resp.is_pointer_button_down_on();
            let toggle = w.kind == WidgetKind::Toggle;
            let lit = if toggle { on } else { on || pressed };
            let face = Rect::from_min_max(body.min + vec2(0.0, 2.0), body.max - vec2(0.0, 2.0));
            p.rect_filled(face, 8.0, if lit { dim(accent) } else { theme::BACKGROUND_HOLLOW });
            p.rect_stroke(face, 8.0, Stroke::new(1.5, dim(accent)), StrokeKind::Inside);
            let ink = if lit { Color32::BLACK } else { text_color };
            // A toggle also spells its state when the face is tall enough; the colour says it anyway.
            let state = (toggle && face.height() >= 46.0).then(|| if on { t!("panels.widget.on") } else { t!("panels.widget.off") });
            let state_h = if state.is_some() { size * 0.85 + 2.0 } else { 0.0 };
            let text_area = Rect::from_min_max(face.min, face.max - vec2(0.0, state_h));
            face_label(&p, &measure, text_area, &caption, size, ink, &mut tip);
            if let Some(state) = state {
                p.text(face.center_bottom() - vec2(0.0, 4.0), Align2::CENTER_BOTTOM, state, FontId::proportional(size * 0.8), dim(ink).gamma_multiply(0.8));
            }
            if toggle {
                if play
                    && resp.clicked()
                    && let Some(v) = values::with_scalar(&info.value, info.component, if on { 0.0 } else { 1.0 })
                {
                    out = Outcome::Set(v);
                }
            } else if play {
                let down = resp.is_pointer_button_down_on();
                if down && *held != Some(w.id) {
                    *held = Some(w.id);
                    if let Some(v) = values::with_scalar(&info.value, info.component, 1.0) {
                        out = Outcome::Press(v);
                    }
                } else if !down && *held == Some(w.id) {
                    *held = None;
                    if let Some(v) = values::with_scalar(&info.value, info.component, 0.0) {
                        out = Outcome::Release(v);
                    }
                }
            }
        }
        WidgetKind::PresetPad => {
            if r.status == TargetStatus::Missing || w.target.is_none() {
                return finish(draw_missing(&p, &measure, rect, usable, size, legend.as_deref(), &mut tip), resp, reason, tip);
            }
            let face = Rect::from_min_max(body.min + vec2(0.0, 2.0), body.max - vec2(0.0, 2.0));
            p.rect_filled(
                face,
                8.0,
                if d.lit { dim(accent) } else { accent.gamma_multiply(if play && resp.is_pointer_button_down_on() { 0.7 } else { 0.35 }) },
            );
            let ink = if d.lit { Color32::BLACK } else { text_color };
            face_label(&p, &measure, face, &caption, size, ink, &mut tip);
            if play && resp.clicked() {
                out = Outcome::Fire;
            }
        }
        WidgetKind::CueGo | WidgetKind::CueBack => {
            let go = w.kind == WidgetKind::CueGo;
            let face = Rect::from_min_max(body.min + vec2(0.0, 2.0), body.max - vec2(0.0, 2.0));
            let fill = if go { Color32::from_rgb(90, 200, 110) } else { theme::BACKGROUND_HOLLOW };
            let pressed = play && resp.is_pointer_button_down_on();
            p.rect_filled(face, 8.0, dim(if pressed { fill.gamma_multiply(0.7) } else { fill }));
            p.rect_stroke(face, 8.0, Stroke::new(1.5, dim(if go { fill } else { accent })), StrokeKind::Inside);
            let texts = cue_texts(go, d.cues.current, d.cue_names);
            let ink = dim(if go { Color32::BLACK } else { text_color });
            let glyph = if go { egui_phosphor::regular::PLAY } else { egui_phosphor::regular::SKIP_BACK };
            // The widget's own name first; below it, smaller, the cue it leads to, then the
            // position in the list, each only when the face is tall enough for it.
            let mut area = face.shrink2(vec2(2.0, 2.0));
            let small = (size * 0.75).max(MIN_FONT);
            if let Some(position) = texts.position.as_ref().filter(|_| area.height() >= 64.0) {
                p.text(area.center_bottom() - vec2(0.0, 2.0), Align2::CENTER_BOTTOM, position, FontId::proportional(small), ink.gamma_multiply(0.75));
                area.max.y -= small * 1.2 + 2.0;
            }
            if area.height() >= 40.0 {
                let f = fit_label_cached(&texts.name, (area.width() - 4.0).max(8.0), area.height(), small, MIN_FONT, 1, &measure);
                if f.truncated {
                    tip = Some(texts.name.clone());
                }
                p.text(area.center_bottom() - vec2(0.0, 2.0), Align2::CENTER_BOTTOM, &f.text, FontId::proportional(f.size), ink.gamma_multiply(0.85));
                area.max.y -= f.size * 1.2 + 2.0;
            }
            let title = cue_button_title(glyph, &caption, area, size, &measure);
            face_label(&p, &measure, area, &title, size, ink, &mut tip);
            if play && resp.clicked() {
                out = Outcome::Fire;
            }
        }
        WidgetKind::Label => {
            let shown = if w.label.is_empty() && d.mode == Mode::Display { t!("panels.default.label") } else { w.label.clone() };
            // The text takes the height of its own lines, centred in the cell without padding.
            let f = fit_label_cached(
                &shown,
                (rect.width() - 8.0).max(8.0),
                rect.height(),
                (rect.height() * 0.6).clamp(MIN_FONT, 28.0),
                MIN_FONT,
                if rect.height() >= 40.0 { 2 } else { 1 },
                &measure,
            );
            if f.truncated {
                tip = Some(shown.clone());
            }
            p.text(rect.center(), Align2::CENTER_CENTER, &f.text, FontId::proportional(f.size), accent);
        }
    }
    finish(out, resp, reason, tip)
}

/// Adds the hover text of a widget (why it cannot be played, then its full name when it is cut).
fn finish(out: Outcome, mut resp: Response, reason: Option<String>, tip: Option<String>) -> (Outcome, Response) {
    let hover = match (reason, tip) {
        (Some(r), Some(full)) => Some(format!("{r}\n{full}")),
        (Some(r), None) => Some(r),
        (None, full) => full,
    };
    if let Some(text) = hover {
        resp = resp.on_hover_text(text);
    }
    (out, resp)
}

/// Font size of the name above a fader, a knob or an XY pad.
fn header_size(size: f32) -> f32 {
    (size * 0.9).clamp(11.0, 16.0)
}

/// Width of the longest value a control shows (its range ends), to keep room for it.
fn value_width(measure: &dyn Fn(&str, f32) -> f32, info: Option<&ParamInfo>, size: f32) -> f32 {
    let Some(info) = info else { return 0.0 };
    let (a, b) = info.range;
    let w = |x: f32| measure(&theme::format_value(x), size);
    w(a).max(w(b)).max(w(info.range.0 + (info.range.1 - info.range.0) * 0.333))
}

/// Writes a name centred on a face, fitted to it (shrunk, then on two lines); `tip` gets the
/// full name when it had to be cut.
fn face_label(p: &egui::Painter, measure: &dyn Fn(&str, f32) -> f32, area: Rect, text: &str, size: f32, ink: Color32, tip: &mut Option<String>) {
    let (width, ideal, lines) = face_fit(area, size);
    let f = fit_label_cached(text, width, area.height(), ideal, MIN_FONT, lines, measure);
    if f.truncated {
        *tip = Some(text.to_string());
    }
    p.text(area.center(), Align2::CENTER_CENTER, &f.text, FontId::proportional(f.size), ink);
}

/// Width, ideal font size and most lines of a name written on a face (see [`face_label`]).
fn face_fit(area: Rect, size: f32) -> (f32, f32, usize) {
    let ideal = (size * 1.1).clamp(12.0, 20.0);
    let lines = if area.height() >= MIN_FONT * 2.6 { 2 } else { 1 };
    ((area.width() - 4.0).max(8.0), ideal, lines)
}

/// Value at the bottom of a widget; `now` is the value being dragged, if any.
fn value_text(p: &egui::Painter, rect: Rect, size: f32, text: &str, ok: bool) {
    let color = if ok { theme::TEXT_HEADER } else { theme::TEXT_SOFT };
    p.text(rect.center_bottom() - vec2(0.0, 6.0), Align2::CENTER_BOTTOM, text, FontId::monospace(size), color);
}

/// Text of the value of a control: the number of its component, or the state of a boolean.
fn fmt_value(info: &ParamInfo, dragged: Option<f32>) -> String {
    let x = dragged.or_else(|| values::scalar(&info.shown, info.component));
    match (x, info.kind) {
        (Some(x), ParamKind::Int) => format!("{}", x.round() as i32),
        (Some(x), _) => theme::format_value(x),
        (None, _) => String::new(),
    }
}

/// An orphan or unbound widget: dimmed, with a warning sign, and its legend under it when it
/// writes its name on its face (see [`missing_legend`]).
fn draw_missing(p: &egui::Painter, measure: &dyn Fn(&str, f32) -> f32, rect: Rect, usable: Usability, size: f32, legend: Option<&str>, tip: &mut Option<String>) -> Outcome {
    let glyph = if usable == Usability::Missing { egui_phosphor::regular::WARNING } else { egui_phosphor::regular::LINK_BREAK };
    let warning = FontId::proportional(size * 1.8);
    let color = theme::WARNING.gamma_multiply(0.7);
    let Some(legend) = legend.filter(|_| rect.height() >= size * 1.8 + MIN_FONT * 1.4 + 8.0) else {
        p.text(rect.center(), Align2::CENTER_CENTER, glyph, warning, color);
        return Outcome::None;
    };
    let face = rect.shrink2(vec2(6.0, 4.0));
    let split = face.top() + face.height() * 0.45;
    p.text(pos2(face.center().x, split), Align2::CENTER_BOTTOM, glyph, warning, color);
    let area = Rect::from_min_max(pos2(face.left(), split + 2.0), face.max);
    face_label(p, measure, area, legend, size * 0.85, theme::TEXT_SOFT, tip);
    Outcome::None
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Command, History, Panel, PanelId};

    #[test]
    fn a_widget_is_usable_unless_its_target_is_gone_or_a_channel_drives_it() {
        use TargetStatus::*;
        assert_eq!(usability(WidgetKind::Fader, Present, false), Usability::Ready);
        assert_eq!(usability(WidgetKind::Fader, Present, true), Usability::Bound);
        assert_eq!(usability(WidgetKind::Fader, Missing, false), Usability::Missing);
        assert_eq!(usability(WidgetKind::Fader, None, false), Usability::NoTarget);
        assert_eq!(usability(WidgetKind::PresetPad, None, false), Usability::NoTarget);
        assert_eq!(usability(WidgetKind::PresetPad, Missing, false), Usability::Missing);
        assert_eq!(usability(WidgetKind::CueGo, None, false), Usability::Ready, "GO needs no target");
        assert_eq!(usability(WidgetKind::Label, None, false), Usability::Ready);
        assert!(why_not(Usability::Ready).is_none());
        assert!(why_not(Usability::Missing).is_some());
    }

    #[test]
    fn resolving_a_target_reads_the_graph_and_never_fails_on_an_orphan() {
        let mut h = History::new(Graph::new());
        let n = h.apply(Command::AddNode { kind: "channels.counter".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        h.apply(Command::AddPanel { panel: Panel::new("P", 4) }).unwrap();
        let mut w = Widget::new(WidgetKind::Fader, [0, 0]);
        w.target = Some(WidgetTarget::Param { node: n, param: "modulo".into(), component: None });
        h.apply(Command::AddWidget { panel: PanelId(1), widget: w.clone() }).unwrap();
        let r = resolve(h.graph(), None, &h.graph().panels()[0].widgets[0]);
        let info = r.param.expect("the target is read");
        assert_eq!(info.node, n);
        assert!(!info.bound);
        assert_eq!(info.shown, info.value);
        h.apply(Command::RemoveNode { node: n }).unwrap();
        let r = resolve(h.graph(), None, &h.graph().panels()[0].widgets[0]);
        assert_eq!(r.status, TargetStatus::Missing);
        assert!(r.param.is_none());
        assert_eq!(usability_of(&w, &r), Usability::Missing);
    }

    #[test]
    fn the_caption_is_the_label_or_the_target() {
        let mut w = Widget::new(WidgetKind::Fader, [0, 0]);
        let r = Resolved { status: TargetStatus::None, param: None, preset: None, preset_id: None };
        assert_eq!(caption(&w, &r), t!("panels.default.unbound"));
        w.label = "Speed".into();
        assert_eq!(caption(&w, &r), "Speed");
        let pad = Widget::new(WidgetKind::PresetPad, [0, 0]);
        let r = Resolved { status: TargetStatus::Present, param: None, preset: Some("Scene B".into()), preset_id: Some(PresetId(2)) };
        assert_eq!(caption(&pad, &r), "Scene B");
    }

    /// Width of a text: 6 points per character at size 10.
    fn measure(text: &str, size: f32) -> f32 {
        text.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * size * 0.6
    }

    #[test]
    fn a_pad_has_one_name_and_a_stable_colour() {
        let mut pad = Widget::new(WidgetKind::PresetPad, [0, 0]);
        let r = Resolved { status: TargetStatus::Present, param: None, preset: Some("Rose clair".into()), preset_id: Some(PresetId(5)) };
        assert_eq!(caption(&pad, &r), "Rose clair");
        pad.label = "  Intro ".into();
        assert_eq!(caption(&pad, &r), "Intro", "the label wins, the preset name is not added");
        assert_eq!(accent_of(&pad, &r), preset_color(PresetId(5)));
        assert_ne!(preset_color(PresetId(1)), preset_color(PresetId(2)));
        pad.color = Some([1, 2, 3, 255]);
        assert_eq!(accent_of(&pad, &r), Color32::from_rgba_unmultiplied(1, 2, 3, 255));
    }

    #[test]
    fn a_label_shrinks_then_wraps_then_truncates() {
        // Fits: ideal size.
        let f = fit_label("Taille", 100.0, 16.0, 10.0, 2, &measure);
        assert_eq!((f.size, f.lines, f.truncated), (16.0, 1, false));
        // Slightly too wide: smaller, still one line, never below the minimum.
        let f = fit_label("Taille fond", 100.0, 16.0, 10.0, 2, &measure);
        assert!(f.size < 16.0 && f.size >= 10.0 && f.lines == 1, "{f:?}");
        assert!(measure(&f.text, f.size) <= 100.0);
        // Too wide even at the minimum: two lines.
        let f = fit_label("Vitesse du fond", 70.0, 16.0, 10.0, 2, &measure);
        assert_eq!(f.lines, 2, "{f:?}");
        assert!(f.text.contains('\n') && !f.truncated);
        assert!(f.text.lines().all(|l| measure(l, f.size) <= 70.0));
        // Last resort: truncated, with an ellipsis, within the width.
        let f = fit_label("Supercalifragilisticexpialidocious", 50.0, 16.0, 10.0, 1, &measure);
        assert!(f.truncated && f.text.ends_with('…'));
        assert!(measure(&f.text, f.size) <= 50.0);
    }

    #[test]
    fn a_label_is_measured_once_for_the_same_box() {
        let calls = std::cell::Cell::new(0);
        let counting = |text: &str, size: f32| {
            calls.set(calls.get() + 1);
            measure(text, size)
        };
        let first = fit_label_cached("Vitesse du fond", 70.0, 40.0, 16.0, 10.0, 2, &counting);
        let measured = calls.get();
        assert!(measured > 0);
        let again = fit_label_cached("Vitesse du fond", 70.0, 40.0, 16.0, 10.0, 2, &counting);
        assert_eq!(calls.get(), measured, "the second frame reads the cache");
        assert_eq!(first, again);
        assert_eq!(first, fit_label("Vitesse du fond", 70.0, 16.0, 10.0, 2, &measure));
        // Another width is another key: measured again.
        fit_label_cached("Vitesse du fond", 120.0, 40.0, 16.0, 10.0, 2, &counting);
        assert!(calls.get() > measured);
    }

    #[test]
    fn a_single_word_is_never_cut_in_the_middle() {
        let f = fit_label("Ouverture", 40.0, 16.0, 10.0, 2, &measure);
        assert_eq!(f.lines, 1, "{f:?}");
        assert!(f.truncated && f.text.ends_with('…'));
    }

    #[test]
    fn go_and_back_name_the_cue_they_lead_to() {
        let names: Vec<String> = ["Intro", "Verse", "Drop", "End"].iter().map(|s| s.to_string()).collect();
        let ready = t!("panels.widget.cue_ready");
        let go = cue_texts(true, None, &names);
        assert_eq!((go.name.as_str(), go.position.as_deref()), ("Intro", Some(ready.as_str())));
        let go = cue_texts(true, Some(1), &names);
        assert_eq!((go.name.as_str(), go.position.as_deref()), ("Drop", Some("2 / 4")));
        let back = cue_texts(false, Some(1), &names);
        assert_eq!(back.name, "Intro");
        assert_eq!(cue_texts(false, Some(0), &names).name, t!("panels.widget.cue_start"));
        assert_eq!(cue_texts(false, None, &names).name, t!("panels.widget.cue_start"));
        assert_eq!(cue_texts(true, Some(3), &names).name, t!("panels.widget.cue_end"));
        let empty = cue_texts(true, None, &[]);
        assert_eq!((empty.name, empty.position), (t!("panels.widget.cue_empty"), None));
        for text in [&go.position, &back.position].into_iter().flatten() {
            assert!(!text.starts_with('-'), "never a bare -/4");
        }
    }

    #[test]
    fn a_widget_whose_target_is_gone_keeps_its_legend() {
        let gone = Resolved { status: TargetStatus::Missing, param: None, preset: None, preset_id: None };
        for kind in [WidgetKind::Button, WidgetKind::Toggle, WidgetKind::PresetPad] {
            let mut w = Widget::new(kind, [0, 0]);
            w.label = "Strobe".into();
            assert_eq!(missing_legend(&w, &gone).as_deref(), Some("Strobe"), "{kind:?}");
            w.label.clear();
            assert_eq!(missing_legend(&w, &gone), Some(t!("panels.default.unbound")), "{kind:?} without a label says it has no target");
        }
        // A fader keeps its name in its header: nothing more on its face.
        let mut fader = Widget::new(WidgetKind::Fader, [0, 0]);
        fader.label = "Speed".into();
        assert_eq!(missing_legend(&fader, &gone), None);
    }

    #[test]
    fn go_and_back_show_their_own_label_first() {
        let glyph = egui_phosphor::regular::SKIP_BACK;
        // Room enough: the glyph and the widget's label.
        let wide = Rect::from_min_size(pos2(0.0, 0.0), vec2(160.0, 40.0));
        assert_eq!(cue_button_title(glyph, "RETOUR", wide, 16.0, &measure), format!("{glyph} RETOUR"));
        // A long label wraps rather than giving way.
        let tall = Rect::from_min_size(pos2(0.0, 0.0), vec2(70.0, 60.0));
        assert_eq!(cue_button_title(glyph, "Retour au debut", tall, 16.0, &measure), format!("{glyph} Retour au debut"));
        // Nothing fits: the bare glyph.
        let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(30.0, 20.0));
        assert_eq!(cue_button_title(glyph, "RETOUR", narrow, 16.0, &measure), glyph);
    }
}
