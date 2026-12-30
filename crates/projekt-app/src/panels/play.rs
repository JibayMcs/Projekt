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
    /// A channel or an expression drives the parameter: the widget only shows it.
    pub bound: bool,
    /// What drives it is an expression.
    pub expression: bool,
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
            let bound = crate::binding::is_driven(n, param);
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
                expression: crate::binding::has_expression(n, param),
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
    /// A channel or an expression drives the parameter.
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

/// Smallest font size (points) of a label: the smallest readable size of the chart.
pub const MIN_FONT: f32 = theme::TEXT_MIN;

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

/// Height of a line of text, as a factor of its font size.
pub const LINE: f32 = 1.25;

/// Fits `text` in a box of `width` x `height`, trying the font sizes of `sizes` (largest first,
/// sizes of the chart only): one line at the largest size that fits, else, when `max_lines`
/// allows it and the box is tall enough, two balanced lines; only as a last resort cut with an ellipsis at the smallest size.
/// `measure` gives the width of a text at a font size.
pub fn fit_steps(text: &str, width: f32, height: f32, sizes: &[f32], max_lines: usize, measure: &dyn Fn(&str, f32) -> f32) -> Fitted {
    let text = text.trim();
    let smallest = sizes.iter().copied().fold(f32::INFINITY, f32::min);
    let smallest = if smallest.is_finite() { smallest } else { theme::TEXT_MIN };
    // One line at any size first (it reads best), then two lines.
    for &size in sizes {
        if (size * LINE <= height || size <= smallest) && measure(text, size) <= width {
            return Fitted { text: text.to_string(), size, lines: 1, truncated: false };
        }
    }
    for &size in sizes {
        if max_lines >= 2 && 2.0 * size * LINE <= height {
            let lines = wrap_two(text, size, measure);
            if lines.len() == 2 && lines.iter().all(|l| measure(l, size) <= width) {
                return Fitted { text: lines.join("\n"), size, lines: 2, truncated: false };
            }
        }
    }
    let cut = truncate_to(text, width, smallest, measure);
    Fitted { truncated: cut != text, text: cut, size: smallest, lines: 1 }
}

/// Key of a cached [`fit_steps`].
#[derive(Hash, PartialEq, Eq)]
struct StepsKey {
    text: String,
    width: u32,
    height: u32,
    sizes: Vec<u32>,
    max_lines: usize,
}

thread_local! {
    static STEPS_CACHE: RefCell<HashMap<StepsKey, Fitted>> = RefCell::new(HashMap::new());
}

/// [`fit_steps`] remembered by its arguments: a caption is measured once, not at each frame.
pub fn fit_steps_cached(text: &str, width: f32, height: f32, sizes: &[f32], max_lines: usize, measure: &dyn Fn(&str, f32) -> f32) -> Fitted {
    let key = StepsKey { text: text.to_string(), width: width.to_bits(), height: height.to_bits(), sizes: sizes.iter().map(|s| s.to_bits()).collect(), max_lines };
    STEPS_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(found) = cache.get(&key) {
            return found.clone();
        }
        let fitted = fit_steps(text, width, height, sizes, max_lines, measure);
        if cache.len() >= FIT_CACHE_MAX {
            cache.clear();
        }
        cache.insert(key, fitted.clone());
        fitted
    })
}

/// The sizes of `all` not larger than `cap` (the size the whole panel agreed on), largest first.
pub fn sizes_up_to(all: &[f32], cap: f32) -> Vec<f32> {
    let kept: Vec<f32> = all.iter().copied().filter(|s| *s <= cap + 1e-3).collect();
    if kept.is_empty() { all.last().copied().into_iter().collect() } else { kept }
}

/// Title of a GO or back button: its glyph and the widget's own name, fitted to `area` with the
/// font sizes `sizes`; the bare glyph only when the name does not fit even at the smallest size.
pub fn cue_button_title(glyph: &str, caption: &str, area: Rect, sizes: &[f32], measure: &dyn Fn(&str, f32) -> f32) -> String {
    let title = format!("{glyph} {caption}");
    if fit_steps_cached(&title, area.width(), area.height(), sizes, 2, measure).truncated { glyph.to_string() } else { title }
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

/// Font sizes shared by the widgets of a panel: two widgets of the same role write their names at
/// the same size (see [`panel_text`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextSizes {
    /// Name written on a face (pad, button, toggle, GO, back).
    pub face: f32,
    /// Header of a fader, a knob, an XY pad.
    pub header: f32,
}

impl Default for TextSizes {
    fn default() -> Self {
        Self { face: theme::FACE_TEXT[0], header: theme::HEADER_TEXT[0] }
    }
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
    /// Font sizes of the panel.
    pub text: TextSizes,
}

/// True for the widgets whose face is the cell itself, their name written on it.
pub fn is_face(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::Button | WidgetKind::Toggle | WidgetKind::PresetPad | WidgetKind::CueGo | WidgetKind::CueBack)
}

/// True for the widgets that carry their name in a header above their control.
pub fn is_headed(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::Fader | WidgetKind::FaderHorizontal | WidgetKind::Knob | WidgetKind::Xy)
}

/// Height of one line of small text and the gap before it, under the name of a face.
fn small_line() -> f32 {
    theme::TEXT_SMALL * LINE + theme::SPACE_2XS
}

/// The texts of a face: its name, then the smaller lines under it (state of a toggle; cue and
/// position of GO and back), before fitting.
fn face_texts(w: &Widget, r: &Resolved, cues: CueStatus, cue_names: &[String], on: bool) -> (String, Vec<String>) {
    let name = caption(w, r);
    match w.kind {
        WidgetKind::Toggle => (name, vec![if on { t!("panels.widget.on") } else { t!("panels.widget.off") }]),
        WidgetKind::CueGo | WidgetKind::CueBack => {
            let go = w.kind == WidgetKind::CueGo;
            let texts = cue_texts(go, cues.current, cue_names);
            let glyph = if go { egui_phosphor::regular::PLAY } else { egui_phosphor::regular::SKIP_BACK };
            (format!("{glyph} {name}"), std::iter::once(texts.name).chain(texts.position).collect())
        }
        _ => (name, Vec::new()),
    }
}

/// How the texts of a face are laid out in its inner area.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceLayout {
    /// The name, fitted.
    pub name: Fitted,
    /// The small lines kept under it, in order.
    pub small: Vec<String>,
    /// The small lines left out (no room): they go to the tooltip.
    pub dropped: Vec<String>,
}

/// Lays out a face: the name first (it keeps its room, at the largest size of `sizes` it fits),
/// then as many of the `small` lines as the height leaves, never cut: a line too wide or without
/// room is left out (and given to the tooltip). A GO or back whose name does not fit even alone
/// shows its bare `glyph`.
pub fn face_layout(name: &str, glyph: Option<&str>, small: &[String], inner: Rect, sizes: &[f32], measure: &dyn Fn(&str, f32) -> f32) -> FaceLayout {
    let (fitting, mut dropped): (Vec<String>, Vec<String>) = small.iter().cloned().partition(|l| measure(l, theme::TEXT_SMALL) <= inner.width());
    let smallest = sizes.iter().copied().fold(f32::INFINITY, f32::min);
    for k in (0..=fitting.len()).rev() {
        let height = inner.height() - k as f32 * small_line();
        if k > 0 && height < smallest * LINE {
            continue;
        }
        let f = fit_steps_cached(name, inner.width(), height, sizes, 2, measure);
        if !f.truncated || k == 0 {
            let (kept, rest) = fitting.split_at(k);
            dropped.extend(rest.iter().cloned());
            let name = match glyph {
                Some(g) if f.truncated => fit_steps_cached(g, inner.width(), height, sizes, 1, measure),
                _ => f,
            };
            return FaceLayout { name, small: kept.to_vec(), dropped };
        }
    }
    unreachable!("k == 0 always returns")
}

/// Font size the name of a face widget takes in `rect` on its own (before the panel agrees on one).
pub fn face_size(w: &Widget, r: &Resolved, rect: Rect, cues: CueStatus, cue_names: &[String], measure: &dyn Fn(&str, f32) -> f32) -> f32 {
    let (name, small) = face_texts(w, r, cues, cue_names, false);
    face_layout(&name, face_glyph(w.kind), &small, rect.shrink(theme::CELL_PADDING), &theme::FACE_TEXT, measure).name.size
}

/// Glyph of a GO or back button (shown alone when its name does not fit).
fn face_glyph(kind: WidgetKind) -> Option<&'static str> {
    match kind {
        WidgetKind::CueGo => Some(egui_phosphor::regular::PLAY),
        WidgetKind::CueBack => Some(egui_phosphor::regular::SKIP_BACK),
        _ => None,
    }
}

/// Font size the header of a headed widget takes in `rect` on its own.
pub fn header_size(w: &Widget, r: &Resolved, rect: Rect, measure: &dyn Fn(&str, f32) -> f32) -> f32 {
    let inner = rect.shrink(theme::CELL_PADDING);
    let room = if r.param.as_ref().is_some_and(|p| p.bound) { theme::TEXT_BODY + theme::SPACE_XS } else { 0.0 };
    fit_steps_cached(&caption(w, r), inner.width() - 2.0 * room, inner.height(), &theme::HEADER_TEXT, 1, measure).size
}

/// The sizes a panel writes its names at: the smallest of what each widget would take alone, per
/// role, so that a long name does not make one pad smaller than its neighbours by accident.
pub fn panel_text(sizes: impl Iterator<Item = (WidgetKind, f32)>) -> TextSizes {
    let mut text = TextSizes::default();
    for (kind, size) in sizes {
        if is_face(kind) {
            text.face = text.face.min(size);
        } else if is_headed(kind) {
            text.header = text.header.min(size);
        }
    }
    text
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

/// Colours of the one surface of a widget: fill, outline and the ink of the text on it.
struct Surface {
    fill: Color32,
    outline: Stroke,
    ink: Color32,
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
    let reason = match usable {
        _ if d.mode != Mode::Play => None,
        Usability::Bound if r.param.as_ref().is_some_and(|p| p.expression) => Some(t!("panels.widget.computed")),
        _ => why_not(usable),
    };

    let accent = accent_of(w, r);
    let ok = usable == Usability::Ready || usable == Usability::Bound && d.mode == Mode::Play;
    let dim = |c: Color32| {
        if usable == Usability::Ready || w.kind == WidgetKind::Label { c } else { c.gamma_multiply(0.5) }
    };
    let hover_fill = ui.visuals().widgets.hovered.weak_bg_fill;
    let p = ui.painter_at(rect);
    let measure = |text: &str, size: f32| p.layout_no_wrap(text.to_string(), FontId::proportional(size), Color32::WHITE).size().x;
    let measure_mono = |text: &str| p.layout_no_wrap(text.to_string(), FontId::monospace(theme::TEXT_MONO), Color32::WHITE).size().x;
    let mut tip: Option<String> = None;
    let hovered = play && resp.hovered();
    let pressed = play && resp.is_pointer_button_down_on();
    let inner = rect.shrink(theme::CELL_PADDING);
    let neutral = Surface {
        fill: if hovered { hover_fill } else { theme::BACKGROUND_NODE },
        outline: Stroke::new(theme::STROKE, theme::BORDER_NODE),
        ink: theme::TEXT,
    };
    let info = r.param.as_ref();
    let legend = missing_legend(w, r);
    let missing = match w.kind {
        WidgetKind::Label | WidgetKind::CueGo | WidgetKind::CueBack => false,
        WidgetKind::PresetPad => r.status == TargetStatus::Missing || w.target.is_none(),
        _ => info.is_none(),
    };
    if missing {
        theme::paint_cell(&p, rect, dim(neutral.fill), Stroke::new(theme::STROKE, dim(neutral.outline.color)));
        draw_missing(&p, &measure, inner, usable, legend.as_deref(), &mut tip);
        return finish(Outcome::None, resp, reason, tip);
    }

    let mut out = Outcome::None;
    let fine = d.fine;
    let mono = FontId::monospace(theme::TEXT_MONO);
    let value_color = if ok { theme::TEXT_HEADER } else { theme::TEXT_SOFT };
    let value_h = theme::TEXT_MONO * LINE;

    // Widgets with a header: one neutral cell, the name centred on top, the control below, the
    // value at the bottom (a horizontal fader writes it at the end of its track).
    if is_headed(w.kind) {
        let Some(info) = info else { return finish(out, resp, reason, tip) };
        theme::paint_cell(&p, rect, dim(neutral.fill), Stroke::new(theme::STROKE, dim(neutral.outline.color)));
        let header_h = d.text.header * LINE;
        let header = Rect::from_min_size(inner.min, vec2(inner.width(), header_h));
        let link = if usable == Usability::Bound { theme::TEXT_BODY + theme::SPACE_XS } else { 0.0 };
        let caption = caption(w, r);
        let f = fit_steps_cached(&caption, (header.width() - 2.0 * link).max(1.0), header_h, &sizes_up_to(&theme::HEADER_TEXT, d.text.header), 1, &measure);
        if f.truncated {
            tip = Some(caption.clone());
        }
        p.text(header.center(), Align2::CENTER_CENTER, &f.text, FontId::proportional(f.size), dim(theme::TEXT_SOFT));
        if link > 0.0 {
            p.text(header.right_center(), Align2::RIGHT_CENTER, egui_phosphor::regular::LINK, FontId::proportional(theme::TEXT_BODY), theme::MODULATION);
        }
        let horizontal = w.kind == WidgetKind::FaderHorizontal;
        let value_row = if horizontal { 0.0 } else { value_h + theme::SPACE_XS };
        let body = Rect::from_min_max(pos2(inner.left(), header.bottom() + theme::SPACE_XS), pos2(inner.right(), inner.bottom() - value_row));
        let value_at = |text: String| p.text(inner.center_bottom(), Align2::CENTER_BOTTOM, text, mono.clone(), value_color);
        let (min, max) = info.range;
        match w.kind {
            WidgetKind::Fader | WidgetKind::FaderHorizontal => {
                let vertical = !horizontal;
                let x = values::scalar(&info.shown, info.component).unwrap_or(min);
                let t = values::to_unit(x, min, max);
                // A horizontal fader keeps the width of its longest value at the end of its track.
                let value_w = if horizontal { value_width(&measure_mono, info) + theme::SPACE_M } else { 0.0 };
                let track_area = Rect::from_min_max(body.min, body.max - vec2(value_w, 0.0));
                let [across, along] = theme::FADER_HANDLE;
                // The handle never leaves the cell: in a low cell it is as high as the track row.
                let across = across.min(if vertical { track_area.width() } else { track_area.height() }).max(theme::FADER_TRACK);
                let (start, len) = if vertical {
                    (track_area.top() + along / 2.0, (track_area.height() - along).max(1.0))
                } else {
                    (track_area.left() + along / 2.0, (track_area.width() - along).max(1.0))
                };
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
                let half = theme::FADER_TRACK / 2.0;
                let (groove, filled, thumb) = if vertical {
                    let cx = track_area.center().x;
                    let y = start + (1.0 - shown_t) * len;
                    (
                        Rect::from_min_max(pos2(cx - half, start), pos2(cx + half, start + len)),
                        Rect::from_min_max(pos2(cx - half, y), pos2(cx + half, start + len)),
                        Rect::from_center_size(pos2(cx, y), vec2(across, along)),
                    )
                } else {
                    let cy = track_area.center().y;
                    let x = start + shown_t * len;
                    (
                        Rect::from_min_max(pos2(start, cy - half), pos2(start + len, cy + half)),
                        Rect::from_min_max(pos2(start, cy - half), pos2(x, cy + half)),
                        Rect::from_center_size(pos2(x, cy), vec2(along, across)),
                    )
                };
                let radius = theme::RADIUS_SMALL;
                p.rect_filled(groove, radius, theme::BACKGROUND_HOLLOW);
                p.rect_filled(filled, radius, dim(accent));
                p.rect_filled(thumb, radius, dim(theme::TEXT_HEADER));
                p.rect_stroke(thumb, radius, Stroke::new(theme::STROKE_STRONG, dim(accent)), StrokeKind::Inside);
                let text = fmt_value(info, new_t.map(|t| values::from_unit(t, min, max)));
                if vertical {
                    value_at(text);
                } else {
                    p.text(pos2(body.right(), track_area.center().y), Align2::RIGHT_CENTER, text, mono.clone(), value_color);
                }
                if let Some(t) = new_t
                    && let Some(v) = values::with_scalar(&info.value, info.component, values::from_unit(t, min, max))
                    && v != info.value
                {
                    out = Outcome::Set(v);
                }
            }
            WidgetKind::Knob => {
                let x = values::scalar(&info.shown, info.component).unwrap_or(min);
                let t = values::to_unit(x, min, max);
                let new_t = (play && resp.dragged()).then(|| values::knob_unit(t, resp.drag_delta(), fine));
                let shown_t = new_t.unwrap_or(t);
                let thickness = theme::FADER_TRACK;
                let radius = (body.width().min(body.height()) / 2.0 - thickness / 2.0).max(thickness);
                let center = body.center();
                let (a0, a1) = (values::KNOB_START, values::KNOB_START + values::KNOB_SWEEP);
                p.add(Shape::line(arc(center, radius, a0, a1), Stroke::new(thickness, theme::BACKGROUND_HOLLOW)));
                if shown_t > 0.0 {
                    p.add(Shape::line(arc(center, radius, a0, values::knob_angle(shown_t)), Stroke::new(thickness, dim(accent))));
                }
                let a = values::knob_angle(shown_t);
                let dir = vec2(a.cos(), a.sin());
                p.line_segment([center + dir * radius * 0.25, center + dir * radius * 0.8], Stroke::new(theme::STROKE_STRONG, dim(theme::TEXT_HEADER)));
                value_at(fmt_value(info, new_t.map(|t| values::from_unit(t, min, max))));
                if let Some(t) = new_t
                    && let Some(v) = values::with_scalar(&info.value, info.component, values::from_unit(t, min, max))
                    && v != info.value
                {
                    out = Outcome::Set(v);
                }
            }
            _ => {
                // XY pad: a recessed field (no outline of its own) inside the cell.
                let v = values::xy(&info.shown).unwrap_or([min, min]);
                let t = [values::to_unit(v[0], min, max), values::to_unit(v[1], min, max)];
                let pad = body;
                let new_t = if play && (resp.dragged() || resp.drag_started() || resp.clicked()) {
                    if fine { Some(values::xy_dragged(t, resp.drag_delta(), pad, true)) } else { resp.interact_pointer_pos().map(|q| values::xy_unit(q, pad)) }
                } else {
                    None
                };
                let shown_t = new_t.unwrap_or(t);
                p.rect_filled(pad, theme::RADIUS_SMALL, theme::BACKGROUND_HOLLOW);
                let dot = values::xy_point(shown_t, pad);
                let line = Stroke::new(theme::STROKE, dim(accent).gamma_multiply(0.6));
                p.line_segment([pos2(pad.left(), dot.y), pos2(pad.right(), dot.y)], line);
                p.line_segment([pos2(dot.x, pad.top()), pos2(dot.x, pad.bottom())], line);
                p.circle_filled(dot, theme::SPACE_M, dim(accent));
                p.circle_stroke(dot, theme::SPACE_M, Stroke::new(theme::STROKE_STRONG, dim(theme::TEXT_HEADER)));
                let xy = [values::from_unit(shown_t[0], min, max), values::from_unit(shown_t[1], min, max)];
                value_at(format!("{}, {}", theme::format_value(xy[0]), theme::format_value(xy[1])));
                if let Some(t) = new_t
                    && let Some(v) = values::with_xy(&info.value, [values::from_unit(t[0], min, max), values::from_unit(t[1], min, max)])
                    && v != info.value
                {
                    out = Outcome::Set(v);
                }
            }
        }
        return finish(out, resp, reason, tip);
    }

    if w.kind == WidgetKind::Label {
        let shown = if w.label.is_empty() && d.mode == Mode::Display { t!("panels.default.label") } else { w.label.clone() };
        // A text has no surface: it sits on the grid, a title of the panel.
        let color = if w.color.is_some() { accent } else { theme::TEXT_HEADER };
        let sizes = [theme::TEXT_HEADING, theme::TEXT_BODY, theme::TEXT_SMALL];
        let f = fit_steps_cached(&shown, rect.width(), rect.height(), &sizes, 2, &measure);
        if f.truncated {
            tip = Some(shown.clone());
        }
        paint_lines(&p, rect.center(), &f, color);
        return finish(out, resp, reason, tip);
    }

    // Faces: the cell IS the pad, the button, GO; one fill, one outline, the text on it.
    let on = info.and_then(|i| values::scalar(&i.shown, i.component)).is_some_and(|x| x >= 0.5);
    let surface = match w.kind {
        WidgetKind::PresetPad => {
            if d.lit {
                Surface { fill: accent, outline: Stroke::new(theme::STROKE_STRONG, theme::TEXT_HEADER), ink: Color32::BLACK }
            } else {
                let strength = if pressed { 0.7 } else if hovered { 0.5 } else { 0.35 };
                Surface { fill: accent.gamma_multiply(strength), outline: Stroke::new(theme::STROKE, accent.gamma_multiply(0.7)), ink: theme::TEXT }
            }
        }
        WidgetKind::Button | WidgetKind::Toggle => {
            let lit = if w.kind == WidgetKind::Toggle { on } else { on || pressed };
            if lit {
                Surface { fill: accent, outline: Stroke::new(theme::STROKE, accent), ink: Color32::BLACK }
            } else {
                Surface { outline: Stroke::new(theme::STROKE, accent), ..neutral }
            }
        }
        WidgetKind::CueGo => {
            let fill = if pressed { theme::OK.gamma_multiply(0.7) } else { theme::OK };
            Surface { fill, outline: Stroke::new(theme::STROKE, theme::OK), ink: Color32::BLACK }
        }
        _ => Surface { fill: if pressed { theme::BACKGROUND_HOLLOW } else { neutral.fill }, outline: Stroke::new(theme::STROKE, accent), ink: theme::TEXT },
    };
    theme::paint_cell(&p, rect, dim(surface.fill), Stroke::new(surface.outline.width, dim(surface.outline.color)));
    let ink = dim(surface.ink);
    let (name, small) = face_texts(w, r, d.cues, d.cue_names, on);
    let sizes = sizes_up_to(&theme::FACE_TEXT, d.text.face);
    let face = face_layout(&name, face_glyph(w.kind), &small, inner, &sizes, &measure);
    // The full texts on hover when the face had to shorten them.
    let mut hidden: Vec<String> = Vec::new();
    if face.name.truncated || face.name.text.replace('\n', " ") != name {
        hidden.push(name.clone());
    }
    hidden.extend(face.dropped.iter().cloned());
    if !hidden.is_empty() {
        tip = Some(hidden.join("\n"));
    }
    // The name and the small lines as one block, centred in the cell.
    let f = &face.name;
    let name_h = f.size * LINE * f.lines as f32;
    let block = name_h + face.small.len() as f32 * small_line();
    let top = inner.center().y - block / 2.0;
    paint_lines(&p, pos2(inner.center().x, top + name_h / 2.0), f, ink);
    let mut y = top + name_h + theme::SPACE_2XS;
    for line in &face.small {
        p.text(pos2(inner.center().x, y), Align2::CENTER_TOP, line, FontId::proportional(theme::TEXT_SMALL), ink.gamma_multiply(0.85));
        y += small_line();
    }

    match w.kind {
        WidgetKind::Toggle => {
            if play
                && resp.clicked()
                && let Some(info) = info
                && let Some(v) = values::with_scalar(&info.value, info.component, if on { 0.0 } else { 1.0 })
            {
                out = Outcome::Set(v);
            }
        }
        WidgetKind::Button => {
            if play && let Some(info) = info {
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
        _ => {
            if play && resp.clicked() {
                out = Outcome::Fire;
            }
        }
    }
    finish(out, resp, reason, tip)
}

/// Paints the lines of a fitted text, each centred, the block centred on `center`.
fn paint_lines(p: &egui::Painter, center: Pos2, f: &Fitted, color: Color32) {
    let height = f.size * LINE;
    let top = center.y - height * f.lines as f32 / 2.0;
    for (i, line) in f.text.lines().enumerate() {
        p.text(pos2(center.x, top + height * (i as f32 + 0.5)), Align2::CENTER_CENTER, line, FontId::proportional(f.size), color);
    }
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

/// Width of the longest value a control shows (its range ends), to keep room for it.
fn value_width(measure: &dyn Fn(&str) -> f32, info: &ParamInfo) -> f32 {
    let (a, b) = info.range;
    let w = |x: f32| measure(&theme::format_value(x));
    w(a).max(w(b)).max(w(a + (b - a) * 0.333))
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
/// writes its name on its face (see [`missing_legend`]). `inner`: the cell inside its padding.
fn draw_missing(p: &egui::Painter, measure: &dyn Fn(&str, f32) -> f32, inner: Rect, usable: Usability, legend: Option<&str>, tip: &mut Option<String>) {
    let glyph = if usable == Usability::Missing { egui_phosphor::regular::WARNING } else { egui_phosphor::regular::LINK_BREAK };
    let warning = FontId::proportional(theme::TEXT_TITLE);
    let color = theme::WARNING.gamma_multiply(0.7);
    let glyph_h = theme::TEXT_TITLE * LINE;
    let Some(legend) = legend.filter(|_| inner.height() >= glyph_h + small_line()) else {
        p.text(inner.center(), Align2::CENTER_CENTER, glyph, warning, color);
        return;
    };
    let f = fit_steps_cached(legend, inner.width(), inner.height() - glyph_h - theme::SPACE_2XS, &[theme::TEXT_SMALL], 2, measure);
    if f.truncated {
        *tip = Some(legend.to_string());
    }
    let block = glyph_h + theme::SPACE_2XS + f.size * LINE * f.lines as f32;
    let top = inner.center().y - block / 2.0;
    p.text(pos2(inner.center().x, top), Align2::CENTER_TOP, glyph, warning, color);
    paint_lines(p, pos2(inner.center().x, top + glyph_h + theme::SPACE_2XS + f.size * LINE * f.lines as f32 / 2.0), &f, theme::TEXT_SOFT);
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
    fn a_name_takes_a_size_of_the_chart_never_one_in_between() {
        let sizes = [22.0, 17.0, 13.5];
        // Fits at the largest size.
        let f = fit_steps("Rose", 200.0, 100.0, &sizes, 2, &measure);
        assert_eq!((f.size, f.lines, f.truncated), (22.0, 1, false));
        // Too wide at 22, fits at 17 on one line: 17, not 21.5.
        let f = fit_steps("Vitesse fond", 130.0, 100.0, &sizes, 2, &measure);
        assert_eq!((f.size, f.lines), (17.0, 1), "{f:?}");
        // A box too low for a size skips it.
        let f = fit_steps("Rose", 200.0, 20.0, &sizes, 2, &measure);
        assert_eq!(f.size, 13.5);
        // Two lines when one does not fit at any size.
        let f = fit_steps("Vitesse du fond", 80.0, 100.0, &sizes, 2, &measure);
        assert_eq!(f.lines, 2, "{f:?}");
        assert!(sizes.contains(&f.size) && f.text.lines().all(|l| measure(l, f.size) <= 80.0));
        // Last resort: cut at the smallest size.
        let f = fit_steps("Supercalifragilisticexpialidocious", 50.0, 100.0, &sizes, 1, &measure);
        assert!(f.truncated && f.size == 13.5 && measure(&f.text, f.size) <= 50.0);
        assert_eq!(fit_steps_cached("Vitesse fond", 130.0, 100.0, &sizes, 2, &measure), fit_steps("Vitesse fond", 130.0, 100.0, &sizes, 2, &measure));
    }

    #[test]
    fn the_widgets_of_a_panel_share_their_sizes_per_role() {
        let text = panel_text([(WidgetKind::PresetPad, 22.0), (WidgetKind::CueGo, 17.0), (WidgetKind::Fader, 12.5), (WidgetKind::Label, 11.0)].into_iter());
        assert_eq!(text, TextSizes { face: 17.0, header: 12.5 }, "a label is not part of either role");
        assert_eq!(panel_text(std::iter::empty()), TextSizes::default());
        assert_eq!(sizes_up_to(&[22.0, 17.0, 13.5], 17.0), vec![17.0, 13.5]);
        assert_eq!(sizes_up_to(&[22.0, 17.0, 13.5], 5.0), vec![13.5]);
        assert!(theme::FACE_TEXT.iter().chain(&theme::HEADER_TEXT).all(|s| *s >= theme::TEXT_MIN));
    }

    #[test]
    fn a_face_keeps_its_name_first_and_never_cuts_a_small_line() {
        let sizes = [17.0, 13.5];
        let small = vec!["Ouverture".to_string(), "2 / 4".to_string()];
        let glyph = egui_phosphor::regular::PLAY;
        // Room for all: the name and both lines.
        let roomy = Rect::from_min_size(pos2(0.0, 0.0), vec2(120.0, 100.0));
        let f = face_layout("> GO", Some(glyph), &small, roomy, &sizes, &measure);
        assert_eq!((f.name.text.as_str(), f.small.len(), f.dropped.len()), ("> GO", 2, 0));
        // Too narrow for "Ouverture": it is left out, not cut; the position stays.
        let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(45.0, 100.0));
        let f = face_layout("> GO", Some(glyph), &small, narrow, &sizes, &measure);
        assert_eq!(f.small, vec!["2 / 4".to_string()]);
        assert_eq!(f.dropped, vec!["Ouverture".to_string()]);
        assert!(!f.name.truncated);
        // Too low for the lines: the name keeps the room.
        let low = Rect::from_min_size(pos2(0.0, 0.0), vec2(120.0, 24.0));
        let f = face_layout("> GO", Some(glyph), &small, low, &sizes, &measure);
        assert!(f.small.is_empty() && f.dropped.len() == 2 && !f.name.truncated);
        // Nothing fits: the bare glyph.
        let tiny = Rect::from_min_size(pos2(0.0, 0.0), vec2(20.0, 20.0));
        assert_eq!(face_layout("> RETOUR", Some(glyph), &small, tiny, &sizes, &measure).name.text, glyph);
    }

    #[test]
    fn go_and_back_show_their_own_label_first() {
        let glyph = egui_phosphor::regular::SKIP_BACK;
        // Room enough: the glyph and the widget's label.
        let wide = Rect::from_min_size(pos2(0.0, 0.0), vec2(160.0, 40.0));
        assert_eq!(cue_button_title(glyph, "RETOUR", wide, &[16.0, 11.0], &measure), format!("{glyph} RETOUR"));
        // A long label wraps rather than giving way.
        let tall = Rect::from_min_size(pos2(0.0, 0.0), vec2(70.0, 60.0));
        assert_eq!(cue_button_title(glyph, "Retour au debut", tall, &[16.0, 11.0], &measure), format!("{glyph} Retour au debut"));
        // Nothing fits: the bare glyph.
        let narrow = Rect::from_min_size(pos2(0.0, 0.0), vec2(30.0, 20.0));
        assert_eq!(cue_button_title(glyph, "RETOUR", narrow, &[16.0, 11.0], &measure), glyph);
    }
}
