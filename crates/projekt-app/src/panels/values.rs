//! Conversions between the value of a parameter and the position of a control (fader, knob, XY
//! pad), and the choice of the widget types offered for a parameter. Pure functions.

use egui::{Pos2, Rect, pos2};
use projekt_graph::{ParamDef, ParamKind, ParamValue, WidgetKind};

/// Share of the movement kept by a fine adjustment (Shift held).
pub const FINE: f32 = 0.1;
/// Pointer travel that sweeps the whole range of a knob (points).
pub const KNOB_TRAVEL: f32 = 160.0;
/// Start and sweep of a knob, in radians (angle 0 points right, y down): from the bottom left
/// to the bottom right through the top.
pub const KNOB_START: f32 = 0.75 * std::f32::consts::PI;
pub const KNOB_SWEEP: f32 = 1.5 * std::f32::consts::PI;

/// Range `(min, max)` of the control of a parameter: its own range, else 0 to 1 (a colour is
/// always 0 to 1). A reversed or empty range is turned into 0 to 1.
pub fn range_of(def: &ParamDef) -> (f32, f32) {
    let (min, max) = match (def.min, def.max) {
        _ if def.type_ == ParamKind::Color => (0.0, 1.0),
        (Some(a), Some(b)) => (a, b),
        (a, b) => (a.unwrap_or(0.0), b.unwrap_or(1.0)),
    };
    if min.is_finite() && max.is_finite() && max > min { (min, max) } else { (0.0, 1.0) }
}

/// Position of `x` in `min..max`, from 0 to 1 (clamped).
pub fn to_unit(x: f32, min: f32, max: f32) -> f32 {
    if max > min { ((x - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 }
}

/// Value at the position `t` (0 to 1, clamped) of `min..max`.
pub fn from_unit(t: f32, min: f32, max: f32) -> f32 {
    min + t.clamp(0.0, 1.0) * (max - min)
}

/// Position, from 0 to 1, of the pointer coordinate `p` along a track starting at `start` and
/// `len` long. A vertical track has its minimum at the bottom.
pub fn line_unit(p: f32, start: f32, len: f32, vertical: bool) -> f32 {
    if len <= 0.0 {
        return 0.0;
    }
    let t = ((p - start) / len).clamp(0.0, 1.0);
    if vertical { 1.0 - t } else { t }
}

/// Position after a drag of `delta` points along a track `len` long (for a vertical track a
/// positive delta, downwards, lowers the value). `fine` divides the movement by ten.
pub fn dragged_unit(t: f32, delta: f32, len: f32, vertical: bool, fine: bool) -> f32 {
    if len <= 0.0 {
        return t.clamp(0.0, 1.0);
    }
    let k = if fine { FINE } else { 1.0 };
    let d = delta / len * k;
    (if vertical { t - d } else { t + d }).clamp(0.0, 1.0)
}

/// Position of a knob after a drag by `delta` (x to the right and y downwards, in points): up or
/// right raises it.
pub fn knob_unit(t: f32, delta: egui::Vec2, fine: bool) -> f32 {
    let k = if fine { FINE } else { 1.0 };
    (t + (delta.x - delta.y) / KNOB_TRAVEL * k).clamp(0.0, 1.0)
}

/// Angle of the pointer of a knob at position `t`.
pub fn knob_angle(t: f32) -> f32 {
    KNOB_START + t.clamp(0.0, 1.0) * KNOB_SWEEP
}

/// Position of the pointer in an XY pad, from 0 to 1 on each axis (y upwards, clamped).
pub fn xy_unit(p: Pos2, pad: Rect) -> [f32; 2] {
    if pad.width() <= 0.0 || pad.height() <= 0.0 {
        return [0.0, 0.0];
    }
    [((p.x - pad.left()) / pad.width()).clamp(0.0, 1.0), (1.0 - (p.y - pad.top()) / pad.height()).clamp(0.0, 1.0)]
}

/// Point of the pad for the position `t` (the inverse of [`xy_unit`]).
pub fn xy_point(t: [f32; 2], pad: Rect) -> Pos2 {
    pos2(pad.left() + t[0].clamp(0.0, 1.0) * pad.width(), pad.bottom() - t[1].clamp(0.0, 1.0) * pad.height())
}

/// Position of an XY pad after a drag by `delta` points: relative, `fine` divides it by ten.
pub fn xy_dragged(t: [f32; 2], delta: egui::Vec2, pad: Rect, fine: bool) -> [f32; 2] {
    if pad.width() <= 0.0 || pad.height() <= 0.0 {
        return t;
    }
    let k = if fine { FINE } else { 1.0 };
    [(t[0] + delta.x / pad.width() * k).clamp(0.0, 1.0), (t[1] - delta.y / pad.height() * k).clamp(0.0, 1.0)]
}

/// The number a control shows for `value`: the whole value for a scalar, the component
/// `component` (the first one by default) of a vector or a colour.
pub fn scalar(value: &ParamValue, component: Option<u8>) -> Option<f32> {
    let i = usize::from(component.unwrap_or(0));
    match value {
        ParamValue::Float(x) => Some(*x),
        ParamValue::Int(x) => Some(*x as f32),
        ParamValue::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        ParamValue::Vec2(v) => v.get(i).copied(),
        ParamValue::Vec3(v) => v.get(i).copied(),
        ParamValue::Color(v) => v.get(i).copied(),
        _ => None,
    }
}

/// `value` with the number `x` written in it (see [`scalar`]): an integer rounds, a boolean is
/// true from 0.5. `None` for a value that holds no number or has no such component.
pub fn with_scalar(value: &ParamValue, component: Option<u8>, x: f32) -> Option<ParamValue> {
    if !x.is_finite() {
        return None;
    }
    let i = usize::from(component.unwrap_or(0));
    Some(match value {
        ParamValue::Float(_) => ParamValue::Float(x),
        ParamValue::Int(_) => ParamValue::Int(x.round() as i32),
        ParamValue::Bool(_) => ParamValue::Bool(x >= 0.5),
        ParamValue::Vec2(v) if i < 2 => {
            let mut v = *v;
            v[i] = x;
            ParamValue::Vec2(v)
        }
        ParamValue::Vec3(v) if i < 3 => {
            let mut v = *v;
            v[i] = x;
            ParamValue::Vec3(v)
        }
        ParamValue::Color(v) if i < 4 => {
            let mut v = *v;
            v[i] = x;
            ParamValue::Color(v)
        }
        _ => return None,
    })
}

/// The two numbers of a Vec2 value.
pub fn xy(value: &ParamValue) -> Option<[f32; 2]> {
    match value {
        ParamValue::Vec2(v) => Some(*v),
        _ => None,
    }
}

/// A Vec2 value with both numbers replaced (`None` for another kind of value).
pub fn with_xy(value: &ParamValue, xy: [f32; 2]) -> Option<ParamValue> {
    (xy.iter().all(|x| x.is_finite()) && matches!(value, ParamValue::Vec2(_))).then_some(ParamValue::Vec2(xy))
}

/// Widget types offered for a parameter of this kind, with the component each one drives; the
/// first is the default one (Float: fader, Bool: toggle, Vec2: XY pad...). Empty for a parameter
/// that cannot be played (text, points, a choice list).
pub fn options(kind: ParamKind, choices: bool) -> Vec<(WidgetKind, Option<u8>)> {
    if choices {
        return Vec::new();
    }
    match kind {
        ParamKind::Float | ParamKind::Int => {
            vec![(WidgetKind::Fader, None), (WidgetKind::FaderHorizontal, None), (WidgetKind::Knob, None)]
        }
        ParamKind::Bool => vec![(WidgetKind::Toggle, None), (WidgetKind::Button, None)],
        ParamKind::Vec2 => vec![(WidgetKind::Xy, None), (WidgetKind::Fader, Some(0)), (WidgetKind::Fader, Some(1))],
        ParamKind::Vec3 => (0..3).map(|c| (WidgetKind::Fader, Some(c))).collect(),
        ParamKind::Color => (0..4).map(|c| (WidgetKind::Fader, Some(c))).collect(),
        ParamKind::Text | ParamKind::Points => Vec::new(),
    }
}

/// Default widget type for a parameter of this kind.
pub fn default_option(kind: ParamKind, choices: bool) -> Option<(WidgetKind, Option<u8>)> {
    options(kind, choices).into_iter().next()
}

/// True if a widget of `kind` can drive a parameter of this kind (a target picked in the add menu).
pub fn accepts(widget: WidgetKind, kind: ParamKind, choices: bool) -> bool {
    match widget {
        WidgetKind::Button | WidgetKind::Toggle => {
            !choices && matches!(kind, ParamKind::Bool | ParamKind::Float | ParamKind::Int)
        }
        WidgetKind::Fader | WidgetKind::FaderHorizontal | WidgetKind::Knob => {
            !choices && matches!(kind, ParamKind::Float | ParamKind::Int | ParamKind::Vec2 | ParamKind::Vec3 | ParamKind::Color)
        }
        WidgetKind::Xy => !choices && kind == ParamKind::Vec2,
        WidgetKind::PresetPad | WidgetKind::CueGo | WidgetKind::CueBack | WidgetKind::Label => false,
    }
}

/// The component a scalar widget drives when it is added on a parameter of this kind: the first
/// one for a vector or colour, none for a scalar.
pub fn default_component(widget: WidgetKind, kind: ParamKind) -> Option<u8> {
    match (widget, kind) {
        (WidgetKind::Xy, _) => None,
        (_, ParamKind::Vec2 | ParamKind::Vec3 | ParamKind::Color) => Some(0),
        _ => None,
    }
}

/// Fade of a preset pad: the one of the first cue that plays the preset, else a default.
pub fn pad_fade(cues: &[projekt_graph::Cue], preset: projekt_graph::PresetId) -> (f32, projekt_graph::FadeCurve) {
    cues.iter().find(|c| c.preset == preset).map_or((PAD_FADE, projekt_graph::FadeCurve::Smooth), |c| (c.fade, c.curve))
}

/// Fade of a pad whose preset is in no cue (seconds).
pub const PAD_FADE: f32 = 1.0;

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Cue, FadeCurve, PresetId};

    fn def(kind: ParamKind, min: Option<f32>, max: Option<f32>) -> ParamDef {
        let mut d = ParamDef::new("p", ParamValue::Float(0.0));
        d.type_ = kind;
        d.min = min;
        d.max = max;
        d
    }

    #[test]
    fn range_falls_back_to_unit() {
        assert_eq!(range_of(&def(ParamKind::Float, Some(-2.0), Some(6.0))), (-2.0, 6.0));
        assert_eq!(range_of(&def(ParamKind::Float, None, None)), (0.0, 1.0));
        assert_eq!(range_of(&def(ParamKind::Float, Some(5.0), None)), (0.0, 1.0), "reversed range");
        assert_eq!(range_of(&def(ParamKind::Color, Some(0.0), Some(255.0))), (0.0, 1.0));
        assert_eq!(range_of(&def(ParamKind::Float, Some(3.0), Some(3.0))), (0.0, 1.0));
    }

    #[test]
    fn unit_conversion_round_trips_over_a_range() {
        let (min, max) = (-10.0, 30.0);
        for x in [-10.0, -3.5, 0.0, 12.0, 30.0] {
            let t = to_unit(x, min, max);
            assert!((from_unit(t, min, max) - x).abs() < 1e-4, "{x}");
        }
        assert_eq!(to_unit(-99.0, min, max), 0.0);
        assert_eq!(to_unit(99.0, min, max), 1.0);
        assert_eq!(from_unit(2.0, min, max), 30.0);
        assert_eq!(from_unit(-1.0, min, max), -10.0);
        assert_eq!(to_unit(1.0, 2.0, 2.0), 0.0, "empty range");
    }

    #[test]
    fn a_vertical_fader_has_its_minimum_at_the_bottom() {
        assert_eq!(line_unit(100.0, 100.0, 200.0, true), 1.0, "top of the track");
        assert_eq!(line_unit(300.0, 100.0, 200.0, true), 0.0, "bottom");
        assert!((line_unit(200.0, 100.0, 200.0, true) - 0.5).abs() < 1e-6);
        assert_eq!(line_unit(0.0, 100.0, 200.0, false), 0.0, "before the start");
        assert_eq!(line_unit(5.0, 0.0, 0.0, false), 0.0, "empty track");
    }

    #[test]
    fn a_fine_drag_moves_ten_times_less() {
        let normal = dragged_unit(0.5, -20.0, 200.0, true, false);
        let fine = dragged_unit(0.5, -20.0, 200.0, true, true);
        assert!((normal - 0.6).abs() < 1e-6, "up raises a vertical fader: {normal}");
        assert!((fine - 0.51).abs() < 1e-6, "{fine}");
        assert!((dragged_unit(0.5, 20.0, 200.0, false, false) - 0.6).abs() < 1e-6);
        assert_eq!(dragged_unit(0.95, -100.0, 200.0, true, false), 1.0, "clamped");
        let knob = knob_unit(0.5, egui::vec2(0.0, -16.0), false);
        let knob_fine = knob_unit(0.5, egui::vec2(0.0, -16.0), true);
        assert!((knob - 0.6).abs() < 1e-6 && (knob_fine - 0.51).abs() < 1e-6);
        assert_eq!(knob_unit(0.0, egui::vec2(0.0, 500.0), false), 0.0);
    }

    #[test]
    fn the_knob_sweeps_three_quarters_of_a_turn() {
        assert!((knob_angle(0.0) - KNOB_START).abs() < 1e-6);
        assert!((knob_angle(1.0) - KNOB_START - KNOB_SWEEP).abs() < 1e-6);
        assert!((knob_angle(5.0) - knob_angle(1.0)).abs() < 1e-6, "clamped");
    }

    #[test]
    fn xy_position_round_trips_and_y_goes_up() {
        let pad = Rect::from_min_max(pos2(10.0, 20.0), pos2(110.0, 220.0));
        assert_eq!(xy_unit(pos2(10.0, 220.0), pad), [0.0, 0.0], "bottom left");
        assert_eq!(xy_unit(pos2(110.0, 20.0), pad), [1.0, 1.0], "top right");
        assert_eq!(xy_unit(pos2(-50.0, 900.0), pad), [0.0, 0.0], "outside is clamped");
        let t = [0.25, 0.75];
        let back = xy_unit(xy_point(t, pad), pad);
        assert!((back[0] - t[0]).abs() < 1e-6 && (back[1] - t[1]).abs() < 1e-6);
        let moved = xy_dragged([0.5, 0.5], egui::vec2(10.0, -20.0), pad, false);
        assert!((moved[0] - 0.6).abs() < 1e-6 && (moved[1] - 0.6).abs() < 1e-6);
        let fine = xy_dragged([0.5, 0.5], egui::vec2(10.0, -20.0), pad, true);
        assert!((fine[0] - 0.51).abs() < 1e-6 && (fine[1] - 0.51).abs() < 1e-6);
    }

    #[test]
    fn scalars_and_components_are_read_and_written() {
        assert_eq!(scalar(&ParamValue::Float(0.5), None), Some(0.5));
        assert_eq!(scalar(&ParamValue::Bool(true), None), Some(1.0));
        assert_eq!(scalar(&ParamValue::Vec2([1.0, 2.0]), Some(1)), Some(2.0));
        assert_eq!(scalar(&ParamValue::Color([0.1, 0.2, 0.3, 0.4]), Some(3)), Some(0.4));
        assert_eq!(scalar(&ParamValue::Vec2([1.0, 2.0]), Some(2)), None);
        assert_eq!(scalar(&ParamValue::Text("x".into()), None), None);

        assert_eq!(with_scalar(&ParamValue::Int(3), None, 4.6), Some(ParamValue::Int(5)));
        assert_eq!(with_scalar(&ParamValue::Bool(false), None, 0.5), Some(ParamValue::Bool(true)));
        assert_eq!(with_scalar(&ParamValue::Bool(true), None, 0.49), Some(ParamValue::Bool(false)));
        assert_eq!(with_scalar(&ParamValue::Vec3([1.0, 2.0, 3.0]), Some(2), 9.0), Some(ParamValue::Vec3([1.0, 2.0, 9.0])));
        assert_eq!(with_scalar(&ParamValue::Vec2([1.0, 2.0]), Some(2), 9.0), None);
        assert_eq!(with_scalar(&ParamValue::Float(1.0), None, f32::NAN), None);
        assert_eq!(with_scalar(&ParamValue::Text("x".into()), None, 1.0), None);

        assert_eq!(xy(&ParamValue::Vec2([1.0, 2.0])), Some([1.0, 2.0]));
        assert_eq!(xy(&ParamValue::Float(1.0)), None);
        assert_eq!(with_xy(&ParamValue::Vec2([0.0, 0.0]), [3.0, 4.0]), Some(ParamValue::Vec2([3.0, 4.0])));
        assert_eq!(with_xy(&ParamValue::Float(0.0), [3.0, 4.0]), None);
    }

    #[test]
    fn the_default_widget_follows_the_kind_of_the_setting() {
        assert_eq!(default_option(ParamKind::Float, false), Some((WidgetKind::Fader, None)));
        assert_eq!(default_option(ParamKind::Int, false), Some((WidgetKind::Fader, None)));
        assert_eq!(default_option(ParamKind::Bool, false), Some((WidgetKind::Toggle, None)));
        assert_eq!(default_option(ParamKind::Vec2, false), Some((WidgetKind::Xy, None)));
        assert_eq!(default_option(ParamKind::Color, false), Some((WidgetKind::Fader, Some(0))));
        assert_eq!(default_option(ParamKind::Text, false), None);
        assert_eq!(default_option(ParamKind::Int, true), None, "a choice list cannot be played");
        assert_eq!(options(ParamKind::Color, false).len(), 4);
        assert_eq!(options(ParamKind::Vec3, false).len(), 3);
    }

    #[test]
    fn every_offered_option_is_accepted_for_its_kind() {
        for kind in [ParamKind::Float, ParamKind::Int, ParamKind::Bool, ParamKind::Vec2, ParamKind::Vec3, ParamKind::Color] {
            for (w, _) in options(kind, false) {
                assert!(accepts(w, kind, false), "{w:?} on {kind:?}");
            }
        }
        assert!(!accepts(WidgetKind::Xy, ParamKind::Float, false));
        assert!(!accepts(WidgetKind::Toggle, ParamKind::Vec2, false));
        assert!(!accepts(WidgetKind::Fader, ParamKind::Text, false));
        assert!(!accepts(WidgetKind::Fader, ParamKind::Int, true));
        assert!(!accepts(WidgetKind::PresetPad, ParamKind::Float, false));
        assert_eq!(default_component(WidgetKind::Fader, ParamKind::Color), Some(0));
        assert_eq!(default_component(WidgetKind::Xy, ParamKind::Vec2), None);
        assert_eq!(default_component(WidgetKind::Fader, ParamKind::Float), None);
    }

    #[test]
    fn a_pad_fades_like_the_first_cue_of_its_preset() {
        let cues = [Cue::new(PresetId(2), 3.0, FadeCurve::Linear), Cue::new(PresetId(2), 9.0, FadeCurve::EaseIn)];
        assert_eq!(pad_fade(&cues, PresetId(2)), (3.0, FadeCurve::Linear));
        assert_eq!(pad_fade(&cues, PresetId(7)), (PAD_FADE, FadeCurve::Smooth));
    }
}
