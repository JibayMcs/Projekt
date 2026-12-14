//! Small curve editor of the `keys` parameter of `channels.keyframes`: add (double click), move
//! (drag), delete (right click) and choose the interpolation of a key. The parameter stays the
//! JSON text read by the node and by the MCP: this editor reads it and writes it back.

use egui::{Color32, Pos2, Sense, Stroke, pos2, vec2};
use serde_json::{Value, json};

use crate::theme;

const INTERPOLATIONS: [&str; 4] = ["constant", "linear", "smooth", "bezier"];
/// Distance from a key at which the pointer grabs it.
const GRAB: f32 = theme::SPACE_M;

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub t: f64,
    pub v: f64,
    pub interpolation: String,
    /// Control points of a Bezier segment, kept as written.
    pub control: Option<Vec<f64>>,
}

/// Reads the text; `None` when it is not a valid list of keys (the editor then stays hidden).
pub fn parse(text: &str) -> Option<Vec<Key>> {
    let root: Value = serde_json::from_str(text).ok()?;
    let list = root.get("keys").unwrap_or(&root).as_array()?;
    let mut keys = Vec::new();
    for item in list {
        let interpolation = item.get("i").and_then(Value::as_str).unwrap_or("linear");
        if !INTERPOLATIONS.contains(&interpolation) {
            return None;
        }
        keys.push(Key {
            t: item.get("t")?.as_f64()?,
            v: item.get("v")?.as_f64()?,
            interpolation: interpolation.to_string(),
            control: item.get("c").and_then(Value::as_array).map(|c| c.iter().filter_map(Value::as_f64).collect()),
        });
    }
    keys.sort_by(|a, b| a.t.total_cmp(&b.t));
    Some(keys)
}

fn round(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0
}

/// Compact JSON text of the keys.
pub fn serialize(keys: &[Key]) -> String {
    let items: Vec<Value> = keys
        .iter()
        .map(|k| {
            let mut item = json!({"t": round(k.t), "v": round(k.v), "i": k.interpolation});
            if let (Some(c), "bezier") = (&k.control, k.interpolation.as_str()) {
                item["c"] = json!(c);
            }
            item
        })
        .collect();
    Value::Array(items).to_string()
}

/// Inserts a key keeping the order; returns its index.
pub fn add(keys: &mut Vec<Key>, t: f64, v: f64) -> usize {
    let i = keys.partition_point(|k| k.t <= t);
    keys.insert(i, Key { t, v, interpolation: "linear".into(), control: None });
    i
}

/// Moves key `i`, its time staying between those of its neighbours.
pub fn move_key(keys: &mut [Key], i: usize, t: f64, v: f64) {
    let min = if i > 0 { keys[i - 1].t } else { f64::NEG_INFINITY };
    let max = if i + 1 < keys.len() { keys[i + 1].t } else { f64::INFINITY };
    keys[i].t = t.clamp(min, max);
    keys[i].v = v;
}

/// Value of the curve at `t` (the editor's drawing: same segments as the node).
fn sample(keys: &[Key], t: f64) -> f64 {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else { return 0.0 };
    if t <= first.t {
        return first.v;
    }
    if t >= last.t {
        return last.v;
    }
    let i = keys.partition_point(|k| k.t <= t) - 1;
    let (a, b) = (&keys[i], &keys[i + 1]);
    let u = (t - a.t) / (b.t - a.t);
    let eased = match a.interpolation.as_str() {
        "constant" => return a.v,
        "smooth" => u * u * (3.0 - 2.0 * u),
        "bezier" => {
            let c = a.control.as_deref().filter(|c| c.len() == 4).unwrap_or(&[0.42, 0.0, 0.58, 1.0]);
            let cubic = |p: f64, q: f64, s: f64| 3.0 * (1.0 - s).powi(2) * s * p + 3.0 * (1.0 - s) * s * s * q + s * s * s;
            let (mut lo, mut hi) = (0.0, 1.0);
            for _ in 0..30 {
                let mid = 0.5 * (lo + hi);
                if cubic(c[0].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0), mid) < u {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            cubic(c[1], c[3], 0.5 * (lo + hi))
        }
        _ => u,
    };
    a.v + (b.v - a.v) * eased
}

/// Draws the editor under the text field. Returns true when the text changed.
pub fn show(ui: &mut egui::Ui, text: &mut String) -> bool {
    let Some(mut keys) = parse(text) else {
        ui.colored_label(theme::WARNING, projekt_i18n::t!("param.keyframes.editor.invalid"));
        return false;
    };
    let id = ui.make_persistent_id("keyframes_editor");
    let (mut selected, mut dragged): (Option<usize>, Option<usize>) = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let mut changed = false;

    ui.label(egui::RichText::new(projekt_i18n::t!("param.keyframes.editor.title")).color(theme::TEXT_SOFT));
    let (area, response) = ui.allocate_exact_size(vec2(ui.available_width().max(theme::SPACE_2XL * 2.0), theme::KEYFRAMES_HEIGHT), Sense::click_and_drag());
    let (t0, t1) = keys.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), k| (a.min(k.t), b.max(k.t)));
    let (t0, t1) = if keys.is_empty() { (0.0, 4.0) } else if t1 - t0 < 1e-6 { (t0 - 2.0, t0 + 2.0) } else { (t0, t1) };
    let (v0, v1) = keys.iter().fold((0.0f64, 1.0f64), |(a, b), k| (a.min(k.v), b.max(k.v)));
    let inner = area.shrink(theme::SPACE_M);
    let to_screen = |t: f64, v: f64| pos2(inner.left() + ((t - t0) / (t1 - t0)) as f32 * inner.width(), inner.bottom() - ((v - v0) / (v1 - v0)) as f32 * inner.height());
    let from_screen = |p: Pos2| (t0 + f64::from((p.x - inner.left()) / inner.width()) * (t1 - t0), v0 + f64::from((inner.bottom() - p.y) / inner.height()) * (v1 - v0));

    let painter = ui.painter_at(area);
    // One surface: the recessed fill of a curve, no border (see `theme::frame_hollow`).
    painter.rect_filled(area, egui::CornerRadius::same(theme::RADIUS_SMALL), theme::BACKGROUND_HOLLOW);
    for zero in [0.0, 1.0] {
        let y = to_screen(t0, zero).y;
        painter.line_segment([pos2(area.left(), y), pos2(area.right(), y)], Stroke::new(theme::STROKE, theme::GRID));
    }
    let steps = (inner.width() as usize).clamp(2, 400);
    let points: Vec<Pos2> = (0..=steps).map(|n| {
        let t = t0 + (t1 - t0) * n as f64 / steps as f64;
        to_screen(t, sample(&keys, t))
    }).collect();
    painter.add(egui::Shape::line(points, Stroke::new(theme::STROKE_ACCENT, theme::ACCENT)));
    for (i, k) in keys.iter().enumerate() {
        let color = if Some(i) == selected { theme::WARNING } else { Color32::WHITE };
        painter.circle_filled(to_screen(k.t, k.v), theme::SPACE_XS, color);
    }

    let key_at = |keys: &[Key], p: Pos2| keys.iter().position(|k| to_screen(k.t, k.v).distance(p) <= GRAB);
    if let Some(p) = response.interact_pointer_pos() {
        if response.drag_started() {
            dragged = key_at(&keys, p);
            if dragged.is_some() {
                selected = dragged;
            }
        }
        if response.dragged() && let Some(i) = dragged {
            let (t, v) = from_screen(p);
            move_key(&mut keys, i, t, v);
            changed = true;
        }
        if response.double_clicked() && key_at(&keys, p).is_none() {
            let (t, v) = from_screen(p);
            selected = Some(add(&mut keys, t, v));
            changed = true;
        } else if response.clicked() {
            selected = key_at(&keys, p);
        }
        if response.secondary_clicked() && let Some(i) = key_at(&keys, p) {
            keys.remove(i);
            selected = None;
            changed = true;
        }
    }
    if response.drag_stopped() {
        dragged = None;
    }
    response.on_hover_text(projekt_i18n::t!("param.keyframes.editor.hint"));

    if let Some(i) = selected.filter(|i| *i < keys.len()) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::PARAM_GAP;
            let size = [theme::SPACE_2XL * 3.0, theme::CONTROL_HEIGHT];
            changed |= ui.add_sized(size, egui::DragValue::new(&mut keys[i].t).speed(0.01).prefix("t ")).changed();
            changed |= ui.add_sized(size, egui::DragValue::new(&mut keys[i].v).speed(0.01).prefix("v ")).changed();
            let current = keys[i].interpolation.clone();
            egui::ComboBox::from_id_salt(id.with("interpolation"))
                .width(ui.available_width())
                .selected_text(projekt_i18n::translate(&format!("param.keyframes.editor.{current}"), &[]))
                .show_ui(ui, |ui| {
                    for name in INTERPOLATIONS {
                        let label = projekt_i18n::translate(&format!("param.keyframes.editor.{name}"), &[]);
                        if ui.selectable_label(current == name, label).clicked() {
                            keys[i].interpolation = name.to_string();
                            changed = true;
                        }
                    }
                })
                .response
                .on_hover_text(projekt_i18n::t!("param.keyframes.editor.interpolation"));
        });
        if changed {
            // Editing the fields can break the order: the neighbours bound the time.
            let (t, v) = (keys[i].t, keys[i].v);
            move_key(&mut keys, i, t, v);
        }
    }
    ui.data_mut(|d| d.insert_temp(id, (selected, dragged)));
    if changed {
        *text = serialize(&keys);
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_serialize_round_trip() {
        let text = r#"[{"t":2,"v":1,"i":"smooth"},{"t":0,"v":0,"i":"bezier","c":[0.1,0,0.9,1]}]"#;
        let keys = parse(text).unwrap();
        assert_eq!(keys[0].t, 0.0);
        let again = parse(&serialize(&keys)).unwrap();
        assert_eq!(keys, again);
        assert!(parse("garbage").is_none());
        assert!(parse(r#"[{"t":0,"v":0,"i":"zigzag"}]"#).is_none());
        assert_eq!(serialize(&[]), "[]");
    }

    #[test]
    fn add_move_and_delete_keep_order() {
        let mut keys = parse(r#"[{"t":0,"v":0},{"t":4,"v":1}]"#).unwrap();
        let i = add(&mut keys, 2.0, 0.5);
        assert_eq!(i, 1);
        assert_eq!(keys.iter().map(|k| k.t).collect::<Vec<_>>(), [0.0, 2.0, 4.0]);
        // Dragging past a neighbour stops at the neighbour.
        move_key(&mut keys, 1, 9.0, 0.25);
        assert_eq!((keys[1].t, keys[1].v), (4.0, 0.25));
        move_key(&mut keys, 0, -3.0, 2.0);
        assert_eq!((keys[0].t, keys[0].v), (-3.0, 2.0));
        keys.remove(1);
        assert_eq!(keys.len(), 2);
    }

    #[test]
    fn drawing_samples_follow_the_interpolation() {
        let keys = parse(r#"[{"t":0,"v":0,"i":"constant"},{"t":2,"v":1,"i":"linear"},{"t":4,"v":3}]"#).unwrap();
        assert_eq!(sample(&keys, 1.0), 0.0);
        assert_eq!(sample(&keys, 3.0), 2.0);
        assert_eq!(sample(&keys, 9.0), 3.0);
    }
}
