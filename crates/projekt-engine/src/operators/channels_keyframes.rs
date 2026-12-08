//! `channels.keyframes`: animation curve made of keys, stored as JSON in the `keys` parameter
//! (readable and editable by hand, by the editor of the parameters panel and by the MCP).
//!
//! Format: `[{"t": 0, "v": 0, "i": "linear"}, {"t": 2, "v": 1, "i": "smooth"}, ...]` where `t` is
//! the time (seconds or beats, see `unit`), `v` the value and `i` the interpolation of the
//! segment that starts at this key: `constant`, `linear` (default), `smooth` (smoothstep) or
//! `bezier` (with `"c": [x1, y1, x2, y2]`, the control points of a CSS-like cubic Bezier
//! normalized on the segment; default ease-in-out `[0.42, 0, 0.58, 1]`). Keys can be written in
//! any order. Before the first key and after the last, the curve holds their value.
//!
//! Source of the position: project time, Ableton's transport, or a channel of the input
//! (`position` of `audio.player` in seconds, `beats` of `ableton.transport` in beats...).
//! The result is a function of the position only, never of the frame rate.

use crate::{Context, OpResult, Operator, Params, operator};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Interpolation {
    Constant,
    Linear,
    Smooth,
    Bezier,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    t: f64,
    v: f32,
    interpolation: Interpolation,
    /// Control points of the Bezier segment.
    control: [f32; 4],
}

const EASE: [f32; 4] = [0.42, 0.0, 0.58, 1.0];

#[derive(Default)]
struct Keyframes {
    /// Last parsed text and its keys: the JSON is read again only when the text changes.
    cache: Option<(String, Vec<Key>)>,
}

/// Reads the JSON text of the keys, sorted by time.
fn parse_keys(text: &str) -> Result<Vec<Key>, String> {
    use serde_json::Value;
    let bad = |e: String| projekt_i18n::t!("engine.channels.keyframes.bad_json", e = e);
    let root: Value = serde_json::from_str(text).map_err(|e| bad(e.to_string()))?;
    let list = root.get("keys").unwrap_or(&root).as_array().ok_or_else(|| projekt_i18n::t!("engine.channels.keyframes.not_a_list"))?;
    let mut keys = Vec::with_capacity(list.len());
    for (n, item) in list.iter().enumerate() {
        let number = |name: &str| item.get(name).and_then(Value::as_f64).filter(|v| v.is_finite());
        let (Some(t), Some(v)) = (number("t"), number("v")) else {
            return Err(projekt_i18n::t!("engine.channels.keyframes.bad_key", n = n + 1));
        };
        let interpolation = match item.get("i").and_then(Value::as_str).unwrap_or("linear") {
            "constant" => Interpolation::Constant,
            "linear" => Interpolation::Linear,
            "smooth" => Interpolation::Smooth,
            "bezier" => Interpolation::Bezier,
            other => return Err(projekt_i18n::t!("engine.channels.keyframes.bad_interpolation", n = n + 1, name = other)),
        };
        let mut control = EASE;
        if let Some(c) = item.get("c") {
            let values: Option<Vec<f32>> = c.as_array().and_then(|a| a.iter().map(|x| x.as_f64().map(|x| x as f32)).collect());
            match values.as_deref() {
                Some([a, b, c, d]) if [a, b, c, d].iter().all(|x| x.is_finite()) => control = [*a, *b, *c, *d],
                _ => return Err(projekt_i18n::t!("engine.channels.keyframes.bad_control", n = n + 1)),
            }
        }
        keys.push(Key { t, v: v as f32, interpolation, control });
    }
    keys.sort_by(|a, b| a.t.total_cmp(&b.t));
    Ok(keys)
}

/// Eased progress of a Bezier segment: y at the parameter where x equals `u` (0 to 1).
fn bezier(c: [f32; 4], u: f32) -> f32 {
    let (x1, y1, x2, y2) = (c[0].clamp(0.0, 1.0), c[1], c[2].clamp(0.0, 1.0), c[3]);
    let cubic = |a: f32, b: f32, s: f32| {
        let m = 1.0 - s;
        3.0 * m * m * s * a + 3.0 * m * s * s * b + s * s * s
    };
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if cubic(x1, x2, mid) < u {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    cubic(y1, y2, 0.5 * (lo + hi))
}

/// Value of the curve at time `t`.
fn sample(keys: &[Key], t: f64) -> f32 {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else { return 0.0 };
    if t <= first.t {
        return first.v;
    }
    if t >= last.t {
        return last.v;
    }
    let i = keys.partition_point(|k| k.t <= t) - 1;
    let (a, b) = (keys[i], keys[i + 1]);
    let u = ((t - a.t) / (b.t - a.t)) as f32;
    let eased = match a.interpolation {
        Interpolation::Constant => return a.v,
        Interpolation::Linear => u,
        Interpolation::Smooth => projekt_graph::camera::smoothstep(u),
        Interpolation::Bezier => bezier(a.control, u),
    };
    a.v + (b.v - a.v) * eased
}

/// Position on the curve (in the unit of the keys), from `position` and the parameters.
fn curve_time(keys: &[Key], position: f64, offset: f64, looped: bool) -> f64 {
    let t = position + offset;
    match (keys.first(), keys.last()) {
        (Some(first), Some(last)) if looped && last.t > first.t => (t - first.t).rem_euclid(last.t - first.t) + first.t,
        _ => t,
    }
}

impl Keyframes {
    fn keys(&mut self, text: String) -> Result<&[Key], String> {
        if self.cache.as_ref().is_none_or(|(t, _)| *t != text) {
            let keys = parse_keys(&text)?;
            self.cache = Some((text, keys));
        }
        Ok(&self.cache.as_ref().unwrap().1)
    }
}

impl Operator for Keyframes {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.int("source") != 2
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let beats = p.int("unit") == 1;
        let position = match p.int("source") {
            0 => {
                let seconds = f64::from(ctx.time);
                if beats { seconds * f64::from(p.float("tempo")) / 60.0 } else { seconds }
            }
            1 => match ctx.ableton {
                Some(s) => {
                    let position = s.position();
                    if beats { position } else { position * 60.0 / f64::from(s.transport().bpm.max(1.0)) }
                }
                None => 0.0,
            },
            _ => {
                let channel = p.text("channel");
                if ctx.input("input").is_none() {
                    return Err(projekt_i18n::t!("engine.channels.keyframes.no_input"));
                }
                f64::from(
                    ctx.channel("input", &channel)
                        .ok_or_else(|| projekt_i18n::t!("engine.channels.keyframes.channel_missing", channel = channel))?,
                )
            }
        };
        let (offset, looped) = (f64::from(p.float("offset")), p.bool("loop"));
        let keys = self.keys(p.text("keys"))?;
        let t = curve_time(keys, position, offset, looped);
        let progress = match (keys.first(), keys.last()) {
            (Some(a), Some(b)) if b.t > a.t => ((t - a.t) / (b.t - a.t)).clamp(0.0, 1.0) as f32,
            _ => 0.0,
        };
        Ok(OpResult::Channels(vec![
            ("value".to_string(), sample(keys, t)),
            ("time".to_string(), t as f32),
            ("progress".to_string(), progress),
        ]))
    }
}

operator!("channels.keyframes", Keyframes);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    const MIXED: &str = r#"[
        {"t": 2, "v": 1, "i": "smooth"},
        {"t": 0, "v": 0, "i": "constant"},
        {"t": 4, "v": 3, "i": "linear"},
        {"t": 6, "v": 3, "i": "bezier", "c": [0, 0, 1, 1]},
        {"t": 8, "v": 0}
    ]"#;

    #[test]
    fn parsing_sorts_and_reports_errors() {
        let keys = parse_keys(MIXED).unwrap();
        assert_eq!(keys.iter().map(|k| k.t).collect::<Vec<_>>(), [0.0, 2.0, 4.0, 6.0, 8.0]);
        assert_eq!(keys[1].interpolation, Interpolation::Smooth);
        assert_eq!(keys[4].interpolation, Interpolation::Linear);
        assert!(parse_keys("{\"keys\": [{\"t\": 0, \"v\": 1}]}").is_ok());
        assert!(parse_keys("[{\"t\": 0}]").unwrap_err().contains('1'));
        assert!(parse_keys("[{\"t\": 0, \"v\": 0, \"i\": \"zigzag\"}]").unwrap_err().contains("zigzag"));
        assert!(parse_keys("not json").is_err());
        assert!(parse_keys("[{\"t\": 0, \"v\": 0, \"c\": [1, 2]}]").is_err());
        assert!(parse_keys("[]").unwrap().is_empty());
    }

    #[test]
    fn interpolations_at_known_times() {
        let keys = parse_keys(MIXED).unwrap();
        // Before and after: held.
        approx(sample(&keys, -5.0), 0.0);
        approx(sample(&keys, 100.0), 0.0);
        // Constant segment 0..2: holds 0 until the next key.
        approx(sample(&keys, 1.9), 0.0);
        approx(sample(&keys, 2.0), 1.0);
        // Smooth segment 2..4 from 1 to 3: halfway is 2, quarter is smoothstep(0.25) = 0.15625.
        approx(sample(&keys, 3.0), 2.0);
        approx(sample(&keys, 2.5), 1.0 + 2.0 * 0.15625);
        // Linear 4..6 constant 3; the Bezier segment 6..8 with a straight diagonal (0,0,1,1) is linear.
        approx(sample(&keys, 5.0), 3.0);
        approx(sample(&keys, 7.0), 1.5);
        // The default ease-in-out is symmetrical: 0.5 at the middle, below linear early on.
        approx(bezier(EASE, 0.5), 0.5);
        assert!(bezier(EASE, 0.2) < 0.2);
        approx(bezier(EASE, 0.0), 0.0);
        approx(bezier(EASE, 1.0), 1.0);
    }

    #[test]
    fn loop_wraps_the_time() {
        let keys = parse_keys(MIXED).unwrap();
        approx(curve_time(&keys, 9.0, 0.0, true) as f32, 1.0);
        approx(curve_time(&keys, 9.0, 0.0, false) as f32, 9.0);
        approx(curve_time(&keys, 1.0, 2.0, false) as f32, 3.0);
    }

    #[test]
    fn follows_project_time_and_beats() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.keyframes");
        param(&mut g, n, "keys", ParamValue::Text(r#"[{"t":0,"v":0},{"t":4,"v":8}]"#.into()));
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        approx(channel(&e, n, "value"), 2.0);
        approx(channel(&e, n, "progress"), 0.25);
        approx(channel(&e, n, "time"), 1.0);
        // In beats at 120 BPM: 1 s is 2 beats.
        crate::tests::int(&mut g, n, "unit", 1);
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        approx(channel(&e, n, "value"), 4.0);
        // The keys can be changed by writing the text: the node follows.
        param(&mut g, n, "keys", ParamValue::Text(r#"[{"t":0,"v":10},{"t":4,"v":10}]"#.into()));
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        approx(channel(&e, n, "value"), 10.0);
    }

    #[test]
    fn reads_an_input_channel() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("position = 3".into()));
        let n = add_node(&mut g, "channels.keyframes");
        crate::tests::int(&mut g, n, "source", 2);
        param(&mut g, n, "keys", ParamValue::Text(r#"[{"t":0,"v":0},{"t":4,"v":8}]"#.into()));
        link(&mut g, c, n, "input");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        approx(channel(&e, n, "value"), 6.0);
    }

    #[test]
    fn invalid_keys_reported_and_empty_is_zero() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.keyframes");
        param(&mut g, n, "keys", ParamValue::Text("[{\"t\": 1}]".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
        param(&mut g, n, "keys", ParamValue::Text("[]".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_none());
        approx(channel(&e, n, "value"), 0.0);
    }
}
