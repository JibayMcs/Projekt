//! Drawing and playing one widget of a panel.
//!
//! [`resolve`] reads what a widget drives from the graph and the engine; [`draw`] paints it and
//! returns what the user did as an [`Outcome`], which the window turns into commands. Nothing
//! here writes to the graph.

use egui::{Align2, Color32, FontId, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use projekt_engine::Engine;
use projekt_engine::cues::CueStatus;
use projekt_graph::{Graph, NodeId, ParamKind, ParamValue, TargetStatus, Widget, WidgetId, WidgetKind, WidgetTarget, registry};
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
}

/// Reads the target of `w`.
pub fn resolve(g: &Graph, engine: Option<&Engine>, w: &Widget) -> Resolved {
    let status = g.widget_target_status(w);
    let mut r = Resolved { status, param: None, preset: None };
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

/// Text shown on the widget: its label, else the name of what it drives.
pub fn caption(w: &Widget, r: &Resolved) -> String {
    if !w.label.is_empty() {
        return w.label.clone();
    }
    match w.kind {
        WidgetKind::CueGo => t!("panels.default.go"),
        WidgetKind::CueBack => t!("panels.default.back"),
        WidgetKind::Label => String::new(),
        _ => r.param.as_ref().map(|p| p.title.clone()).or_else(|| r.preset.clone()).unwrap_or_else(|| t!("panels.default.unbound")),
    }
}

/// Colour of a widget.
pub fn accent_of(w: &Widget) -> Color32 {
    w.color.map_or(ACCENT, |c| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]))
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
    let mut resp = ui.interact(rect, id, sense);
    if d.mode == Mode::Play && let Some(text) = why_not(usable) {
        resp = resp.on_hover_text(text);
    }

    let accent = accent_of(w);
    let ok = usable == Usability::Ready || usable == Usability::Bound && d.mode == Mode::Play;
    let dim = |c: Color32| if usable == Usability::Ready || w.kind == WidgetKind::Label { c } else { c.gamma_multiply(0.5) };
    let p = ui.painter_at(rect);
    let size = (rect.width().min(rect.height()) * 0.2).clamp(12.0, 22.0);
    let hovered = play && resp.hovered();
    if w.kind != WidgetKind::Label {
        let bg = if d.lit { accent.gamma_multiply(0.35) } else if hovered { Color32::from_rgb(44, 46, 54) } else { theme::BACKGROUND_NODE };
        p.rect_filled(rect, 8.0, dim(bg));
        let border = if d.lit { accent } else { theme::BORDER_NODE };
        p.rect_stroke(rect, 8.0, Stroke::new(if d.lit { 2.0 } else { 1.0 }, dim(border)), StrokeKind::Inside);
    }
    let caption = caption(w, r);
    let text_color = dim(theme::TEXT);
    let mut caption_height = 0.0;
    if !caption.is_empty() && w.kind != WidgetKind::Label {
        let shown = theme::truncate(&caption, ((rect.width() / (size * 0.55)) as usize).max(4));
        p.text(rect.center_top() + vec2(0.0, 6.0), Align2::CENTER_TOP, shown, FontId::proportional(size * 0.8), dim(theme::TEXT_SOFT));
        caption_height = size * 0.8 + 10.0;
    }
    if usable == Usability::Bound {
        p.text(rect.right_top() + vec2(-6.0, 4.0), Align2::RIGHT_TOP, egui_phosphor::regular::LINK, FontId::proportional(size * 0.8), theme::MODULATION);
    }
    let value_row = size + 6.0;
    let body = Rect::from_min_max(rect.min + vec2(8.0, caption_height), rect.max - vec2(8.0, 6.0));

    let mut out = Outcome::None;
    let info = r.param.as_ref();
    let fine = d.fine;
    match w.kind {
        WidgetKind::Fader | WidgetKind::FaderHorizontal => {
            let vertical = w.kind == WidgetKind::Fader;
            let Some(info) = info else { return (draw_missing(&p, rect, usable, size), resp) };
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
            value_text(&p, rect, size, &fmt_value(info, new_t.map(|t| values::from_unit(t, min, max))), ok);
            if let Some(t) = new_t
                && let Some(v) = values::with_scalar(&info.value, info.component, values::from_unit(t, min, max))
                && v != info.value
            {
                out = Outcome::Set(v);
            }
        }
        WidgetKind::Knob => {
            let Some(info) = info else { return (draw_missing(&p, rect, usable, size), resp) };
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
            let Some(info) = info else { return (draw_missing(&p, rect, usable, size), resp) };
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
            let Some(info) = info else { return (draw_missing(&p, rect, usable, size), resp) };
            let on = values::scalar(&info.shown, info.component).is_some_and(|x| x >= 0.5);
            let pressed = play && resp.is_pointer_button_down_on();
            let toggle = w.kind == WidgetKind::Toggle;
            let lit = if toggle { on } else { on || pressed };
            let face = Rect::from_min_max(body.min + vec2(0.0, 2.0), body.max - vec2(0.0, 2.0));
            p.rect_filled(face, 8.0, if lit { dim(accent) } else { theme::BACKGROUND_HOLLOW });
            p.rect_stroke(face, 8.0, Stroke::new(1.5, dim(accent)), StrokeKind::Inside);
            let state = if on { t!("panels.widget.on") } else { t!("panels.widget.off") };
            let ink = if lit { Color32::BLACK } else { text_color };
            p.text(face.center(), Align2::CENTER_CENTER, state, FontId::proportional(size * 1.1), ink);
            if toggle {
                if play && resp.clicked()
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
                return (draw_missing(&p, rect, usable, size), resp);
            }
            let name = r.preset.clone().unwrap_or_default();
            let face = Rect::from_min_max(body.min + vec2(0.0, 2.0), body.max - vec2(0.0, 2.0));
            p.rect_filled(face, 8.0, if d.lit { dim(accent) } else { accent.gamma_multiply(if play && resp.is_pointer_button_down_on() { 0.7 } else { 0.35 }) });
            let ink = if d.lit { Color32::BLACK } else { text_color };
            p.text(face.center(), Align2::CENTER_CENTER, theme::truncate(&name, ((face.width() / (size * 0.55)) as usize).max(4)), FontId::proportional(size * 1.1), ink);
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
            let status = match d.cues.current {
                Some(i) => t!("panels.widget.cue_position", n = i + 1, count = d.cues.count),
                None => t!("panels.widget.cue_none", count = d.cues.count),
            };
            let glyph = if go { egui_phosphor::regular::PLAY } else { egui_phosphor::regular::SKIP_BACK };
            let ink = if go { Color32::BLACK } else { text_color };
            p.text(face.center() - vec2(0.0, size * 0.4), Align2::CENTER_CENTER, glyph, FontId::proportional(size * 1.6), dim(ink));
            p.text(face.center_bottom() - vec2(0.0, 4.0), Align2::CENTER_BOTTOM, status, FontId::proportional(size * 0.75), dim(ink));
            if play && resp.clicked() {
                out = Outcome::Fire;
            }
        }
        WidgetKind::Label => {
            let shown = if w.label.is_empty() && d.mode == Mode::Display { t!("panels.default.label") } else { w.label.clone() };
            p.text(rect.center(), Align2::CENTER_CENTER, shown, FontId::proportional(size * 1.4), accent);
        }
    }
    (out, resp)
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

/// An orphan or unbound widget: dimmed, with a warning sign.
fn draw_missing(p: &egui::Painter, rect: Rect, usable: Usability, size: f32) -> Outcome {
    let glyph = if usable == Usability::Missing { egui_phosphor::regular::WARNING } else { egui_phosphor::regular::LINK_BREAK };
    p.text(rect.center(), Align2::CENTER_CENTER, glyph, FontId::proportional(size * 1.8), theme::WARNING.gamma_multiply(0.7));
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
        let r = Resolved { status: TargetStatus::None, param: None, preset: None };
        assert_eq!(caption(&w, &r), t!("panels.default.unbound"));
        w.label = "Speed".into();
        assert_eq!(caption(&w, &r), "Speed");
        let pad = Widget::new(WidgetKind::PresetPad, [0, 0]);
        let r = Resolved { status: TargetStatus::Present, param: None, preset: Some("Scene B".into()) };
        assert_eq!(caption(&pad, &r), "Scene B");
    }
}
