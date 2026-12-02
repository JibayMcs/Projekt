//! `channels.pattern`: periodic shape locked to the time, to the beats or to an incoming phase.
//!
//! The position `x = source * frequency + phase_offset` counts cycles: `step` is the whole
//! part (the index of the written step for the `steps` shape) and `phase` the fractional part
//! (0 to 1). `value` is the shape (0 to 1) mapped onto `min..max`.
//!
//! Sources: project time (seconds), project beats (`tempo`), Ableton beats, or a channel of the
//! input (beats of `channels.beat`, phase of another pattern...). The result depends only on the
//! source, never on the frame rate.

use crate::{Context, OpResult, Operator, Params, operator};

/// Shapes, in the order of the `shape` choices.
const SINE: i32 = 0;
const TRIANGLE: i32 = 1;
const SQUARE: i32 = 2;
const RAMP: i32 = 3;
const RANDOM: i32 = 4;
const STEPS: i32 = 5;

#[derive(Default)]
struct Pattern;

/// Deterministic pseudo-random number in 0..1 from an integer lattice point and a seed.
fn hash01(n: i64, seed: i32) -> f32 {
    let mut h = (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (seed as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// Reads the written steps: numbers separated by spaces, commas or semicolons.
fn parse_steps(text: &str) -> Result<Vec<f32>, String> {
    let mut steps = Vec::new();
    for piece in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|p| !p.is_empty()) {
        let v: f32 = piece.parse().map_err(|_| projekt_i18n::t!("engine.channels.pattern.bad_step", piece = piece))?;
        if !v.is_finite() {
            return Err(projekt_i18n::t!("engine.channels.pattern.bad_step", piece = piece));
        }
        steps.push(v);
    }
    if steps.is_empty() {
        return Err(projekt_i18n::t!("engine.channels.pattern.no_steps"));
    }
    Ok(steps)
}

/// Shape value (0 to 1 for the standard shapes) at `cycle` (whole part) and `phase` (0 to 1).
fn shape(kind: i32, cycle: i64, phase: f32, width: f32, seed: i32, steps: &[f32]) -> f32 {
    match kind {
        SINE => 0.5 + 0.5 * (std::f32::consts::TAU * phase).sin(),
        TRIANGLE => 1.0 - (2.0 * phase - 1.0).abs(),
        SQUARE => {
            if phase < width {
                1.0
            } else {
                0.0
            }
        }
        RAMP => phase,
        RANDOM => {
            let a = hash01(cycle, seed);
            let b = hash01(cycle + 1, seed);
            let s = phase * phase * (3.0 - 2.0 * phase);
            a + (b - a) * s
        }
        _ => steps[((phase * steps.len() as f32) as usize).min(steps.len() - 1)],
    }
}

/// Evaluates the pattern at source position `source`: `(value, step, phase)`.
fn evaluate_at(p: Params<'_>, source: f64, steps: &[f32]) -> (f32, f32, f32) {
    let x = source * f64::from(p.float("frequency")) + f64::from(p.float("phase_offset"));
    let cycle = x.floor();
    let phase = (x - cycle) as f32;
    let kind = p.int("shape");
    let s = shape(kind, cycle as i64, phase, p.float("width"), p.int("seed"), steps);
    let (min, max) = (p.float("min"), p.float("max"));
    let step = if kind == STEPS { ((phase * steps.len() as f32) as usize).min(steps.len() - 1) as f32 } else { cycle as f32 };
    (min + (max - min) * s, step, phase)
}

impl Operator for Pattern {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.int("source") != 3
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let steps = if p.int("shape") == STEPS { parse_steps(&p.text("steps"))? } else { Vec::new() };
        let source = match p.int("source") {
            0 => f64::from(ctx.time),
            1 => f64::from(ctx.time) * f64::from(p.float("tempo")) / 60.0,
            2 => ctx.ableton.map_or(0.0, |s| s.position()),
            _ => {
                let channel = p.text("channel");
                if ctx.input("input").is_none() {
                    return Err(projekt_i18n::t!("engine.channels.pattern.no_input"));
                }
                f64::from(
                    ctx.channel("input", &channel)
                        .ok_or_else(|| projekt_i18n::t!("engine.channels.pattern.channel_missing", channel = channel))?,
                )
            }
        };
        let (value, step, phase) = evaluate_at(p, source, &steps);
        Ok(OpResult::Channels(vec![("value".to_string(), value), ("step".to_string(), step), ("phase".to_string(), phase)]))
    }
}

operator!("channels.pattern", Pattern);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn standard_shapes_at_known_phases() {
        let none: [f32; 0] = [];
        approx(shape(SINE, 0, 0.0, 0.5, 0, &none), 0.5);
        approx(shape(SINE, 0, 0.25, 0.5, 0, &none), 1.0);
        approx(shape(SINE, 0, 0.75, 0.5, 0, &none), 0.0);
        approx(shape(TRIANGLE, 0, 0.0, 0.5, 0, &none), 0.0);
        approx(shape(TRIANGLE, 0, 0.5, 0.5, 0, &none), 1.0);
        approx(shape(TRIANGLE, 0, 0.25, 0.5, 0, &none), 0.5);
        approx(shape(SQUARE, 0, 0.4, 0.5, 0, &none), 1.0);
        approx(shape(SQUARE, 0, 0.6, 0.5, 0, &none), 0.0);
        approx(shape(RAMP, 0, 0.3, 0.5, 0, &none), 0.3);
    }

    #[test]
    fn random_is_deterministic_continuous_and_seeded() {
        let a0 = shape(RANDOM, 3, 0.0, 0.5, 7, &[]);
        approx(a0, hash01(3, 7));
        // Continuity at the cycle boundary.
        approx(shape(RANDOM, 3, 1.0, 0.5, 7, &[]), shape(RANDOM, 4, 0.0, 0.5, 7, &[]));
        assert_eq!(shape(RANDOM, 3, 0.37, 0.5, 7, &[]), shape(RANDOM, 3, 0.37, 0.5, 7, &[]));
        assert_ne!(hash01(3, 7), hash01(3, 8));
        assert!((0..100).all(|n| (0.0..1.0).contains(&hash01(n, 1))));
    }

    #[test]
    fn steps_text_parsing() {
        assert_eq!(parse_steps("0 1 0.5 1").unwrap(), [0.0, 1.0, 0.5, 1.0]);
        assert_eq!(parse_steps("1, 2;3").unwrap(), [1.0, 2.0, 3.0]);
        assert!(parse_steps("1 x").unwrap_err().contains('x'));
        assert!(parse_steps("  ").is_err());
    }

    #[test]
    fn steps_follow_the_time() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.pattern");
        crate::tests::int(&mut g, n, "shape", STEPS);
        param(&mut g, n, "steps", ParamValue::Text("0 1 0.5 1".into()));
        // One cycle per second: steps of 0.25 s.
        for (t, step, value) in [(0.0, 0.0, 0.0), (0.3, 1.0, 1.0), (0.6, 2.0, 0.5), (0.9, 3.0, 1.0), (1.1, 0.0, 0.0)] {
            e.evaluate(g.graph(), t, &[n]).unwrap();
            approx(channel(&e, n, "step"), if t > 1.0 { 0.0 } else { step });
            approx(channel(&e, n, "value"), value);
        }
        approx(channel(&e, n, "phase"), 0.1);
    }

    #[test]
    fn sine_on_project_beats_with_range() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.pattern");
        crate::tests::int(&mut g, n, "source", 1);
        param(&mut g, n, "tempo", ParamValue::Float(120.0));
        param(&mut g, n, "frequency", ParamValue::Float(0.25));
        param(&mut g, n, "min", ParamValue::Float(-1.0));
        param(&mut g, n, "max", ParamValue::Float(1.0));
        // 120 BPM: 2 beats per second; a cycle lasts 4 beats = 2 s. At 0.5 s: phase 0.25, peak.
        e.evaluate(g.graph(), 0.5, &[n]).unwrap();
        approx(channel(&e, n, "phase"), 0.25);
        approx(channel(&e, n, "value"), 1.0);
        e.evaluate(g.graph(), 2.5, &[n]).unwrap();
        approx(channel(&e, n, "step"), 1.0);
        approx(channel(&e, n, "value"), 1.0);
    }

    #[test]
    fn input_channel_drives_the_phase() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("ph = 0.75".into()));
        let n = add_node(&mut g, "channels.pattern");
        crate::tests::int(&mut g, n, "source", 3);
        crate::tests::int(&mut g, n, "shape", RAMP);
        param(&mut g, n, "channel", ParamValue::Text("ph".into()));
        link(&mut g, c, n, "input");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        approx(channel(&e, n, "value"), 0.75);
        approx(channel(&e, n, "phase"), 0.75);
    }

    #[test]
    fn errors_are_reported() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.pattern");
        crate::tests::int(&mut g, n, "shape", STEPS);
        param(&mut g, n, "steps", ParamValue::Text("1 oops".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).unwrap().contains("oops"));
        let m = add_node(&mut g, "channels.pattern");
        crate::tests::int(&mut g, m, "source", 3);
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert!(e.error(m).is_some());
    }
}
