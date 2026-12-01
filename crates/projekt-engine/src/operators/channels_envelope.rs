//! `channels.envelope`: gated ADSR envelope on a channel, with `slope` (derivative) and
//! `integral` (bounded accumulation) of the same channel.
//!
//! The gate is open while the tracked channel is at or above `threshold`. A rising gate starts
//! the attack from the current level, the decay then goes down to `sustain` (the level held
//! while the gate stays open). A falling gate starts the release from the current level.
//! A rising gate during the release restarts the attack from the level reached.
//! Durations are measured on the input time, never on the number of evaluations.

use crate::{Context, OpResult, Operator, Params, operator};

#[derive(Clone, Copy, Default, PartialEq)]
enum Stage {
    #[default]
    Idle,
    Attack {
        start: f32,
        from: f32,
    },
    Decay {
        start: f32,
    },
    Sustain,
    Release {
        start: f32,
        from: f32,
    },
}

#[derive(Default)]
struct Envelope {
    stage: Stage,
    gate: bool,
    time: Option<f32>,
    /// Time and value of the tracked channel at the previous evaluation.
    previous: Option<(f32, f32)>,
    integral: f32,
}

/// Fraction of `duration` elapsed since `start` at time `t`, from 0 to 1 (1 if no duration).
fn fraction(t: f32, start: f32, duration: f32) -> f32 {
    if duration <= 0.0 { 1.0 } else { ((t - start) / duration).clamp(0.0, 1.0) }
}

/// Moves the stage forward up to time `t`: each transition comes after the previous one.
fn advance(stage: &mut Stage, t: f32, p: &Params<'_>) {
    loop {
        let next = match *stage {
            Stage::Idle | Stage::Sustain => None,
            Stage::Attack { start, .. } => {
                let a = p.float("attack").max(0.0);
                (t >= start + a).then_some(Stage::Decay { start: start + a })
            }
            Stage::Decay { start } => {
                let d = p.float("decay").max(0.0);
                (t >= start + d).then_some(Stage::Sustain)
            }
            Stage::Release { start, .. } => {
                let r = p.float("release").max(0.0);
                (t >= start + r).then_some(Stage::Idle)
            }
        };
        match next {
            Some(s) => *stage = s,
            None => break,
        }
    }
}

/// Level of the envelope at time `t`, the stage being already up to date.
fn level(stage: Stage, t: f32, p: &Params<'_>) -> f32 {
    let sustain = p.float("sustain").clamp(0.0, 1.0);
    match stage {
        Stage::Idle => 0.0,
        Stage::Attack { start, from } => from + (1.0 - from) * fraction(t, start, p.float("attack").max(0.0)),
        Stage::Decay { start } => 1.0 + (sustain - 1.0) * fraction(t, start, p.float("decay").max(0.0)),
        Stage::Sustain => sustain,
        Stage::Release { start, from } => from * (1.0 - fraction(t, start, p.float("release").max(0.0))),
    }
}

impl Operator for Envelope {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let t = ctx.time;
        if self.time.is_none_or(|prev| t < prev) {
            *self = Envelope::default();
        }
        let channel = p.text("channel");
        let value = ctx
            .channel("input", &channel)
            .ok_or_else(|| projekt_i18n::t!("engine.channels.envelope.channel_missing", channel = channel))?;

        let threshold = p.float("threshold");
        let gate = value >= threshold;
        advance(&mut self.stage, t, &p);
        let current = level(self.stage, t, &p);
        if gate && !self.gate {
            self.stage = Stage::Attack { start: t, from: current };
        } else if !gate && self.gate && self.stage != Stage::Idle {
            self.stage = Stage::Release { start: t, from: current };
        }
        advance(&mut self.stage, t, &p);
        self.gate = gate;
        let envelope = level(self.stage, t, &p);

        // Derivative and bounded integral of the tracked channel (trapezoidal rule).
        let bound = p.float("bound").max(0.0);
        let (slope, integral) = match self.previous {
            Some((prev_t, prev_value)) if t > prev_t => {
                let step = t - prev_t;
                self.integral = (self.integral + 0.5 * (value + prev_value) * step).clamp(-bound, bound);
                ((value - prev_value) / step, self.integral)
            }
            _ => (0.0, self.integral),
        };
        self.previous = Some((t, value));
        self.time = Some(t);

        Ok(OpResult::Channels(vec![
            ("envelope".to_string(), envelope),
            ("slope".to_string(), slope),
            ("integral".to_string(), integral),
        ]))
    }
}

operator!("channels.envelope", Envelope);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn assert_approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    /// Constant `x` linked to the envelope, tracked channel `x`, gate at 0.5.
    fn setup(g: &mut History) -> (NodeId, NodeId) {
        let c = add_node(g, "channels.constant");
        param(g, c, "channels", ParamValue::Text("x = 0".into()));
        let d = add_node(g, "channels.envelope");
        param(g, d, "channel", ParamValue::Text("x".into()));
        param(g, d, "threshold", ParamValue::Float(0.5));
        link(g, c, d, "input");
        (c, d)
    }

    #[test]
    fn attack_decay_sustain_release() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, d) = setup(&mut g);
        param(&mut g, d, "attack", ParamValue::Float(1.0));
        param(&mut g, d, "decay", ParamValue::Float(1.0));
        param(&mut g, d, "sustain", ParamValue::Float(0.5));
        param(&mut g, d, "release", ParamValue::Float(2.0));
        e.evaluate(g.graph(), 0.0, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "envelope"), 0.0);
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        e.evaluate(g.graph(), 1.0, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "envelope"), 0.0);
        e.evaluate(g.graph(), 1.5, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "envelope"), 0.5);
        e.evaluate(g.graph(), 2.0, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "envelope"), 1.0);
        e.evaluate(g.graph(), 2.5, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "envelope"), 0.75);
        e.evaluate(g.graph(), 3.7, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "envelope"), 0.5);
        // Gate closes at 5 s: release from the sustain level.
        param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
        e.evaluate(g.graph(), 5.0, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "envelope"), 0.5);
        e.evaluate(g.graph(), 6.0, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "envelope"), 0.25);
        e.evaluate(g.graph(), 7.0, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "envelope"), 0.0);
    }

    #[test]
    fn gate_closing_during_attack_releases_from_current_level() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, d) = setup(&mut g);
        param(&mut g, d, "attack", ParamValue::Float(2.0));
        param(&mut g, d, "release", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[d]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        e.evaluate(g.graph(), 1.0, &[d]).unwrap();
        e.evaluate(g.graph(), 2.0, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "envelope"), 0.5);
        // The gate closes at 2.25 s: the attack is at 0.625 then, and the release starts from there.
        param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
        e.evaluate(g.graph(), 2.25, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "envelope"), 0.625);
        e.evaluate(g.graph(), 2.75, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "envelope"), 0.3125);
    }

    #[test]
    fn slope_and_bounded_integral() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, d) = setup(&mut g);
        param(&mut g, d, "bound", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[d]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        e.evaluate(g.graph(), 1.0, &[d]).unwrap();
        // Slope (0 to 1 in 1 s) and trapezoidal integral 0.5.
        assert_approx_eq(channel(&e, d, "slope"), 1.0);
        assert_approx_eq(channel(&e, d, "integral"), 0.5);
        e.evaluate(g.graph(), 2.0, &[d]).unwrap();
        assert_approx_eq(channel(&e, d, "slope"), 0.0);
        // 0.5 + 1 would be 1.5: clamped to the bound.
        assert_approx_eq(channel(&e, d, "integral"), 1.0);
    }

    /// Same result whatever the evaluation times: only the times of the input count.
    #[test]
    fn irregular_evaluation_times_give_the_same_envelope() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, d) = setup(&mut g);
        param(&mut g, d, "attack", ParamValue::Float(1.0));
        param(&mut g, d, "decay", ParamValue::Float(0.0));
        param(&mut g, d, "sustain", ParamValue::Float(0.8));
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        for t in [0.0, 0.1, 0.35, 0.9, 1.3] {
            e.evaluate(g.graph(), t, &[d]).unwrap();
        }
        // Gate opened at 0: the attack is over at 1 s, the sustain (0.8) is held after.
        assert_approx_eq(channel(&e, d, "envelope"), 0.8);
    }

    #[test]
    fn missing_channel_reported() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, d) = setup(&mut g);
        param(&mut g, d, "channel", ParamValue::Text("absent".into()));
        e.evaluate(g.graph(), 0.0, &[d]).unwrap();
        assert!(e.error(d).unwrap().contains("absent"));
    }
}
