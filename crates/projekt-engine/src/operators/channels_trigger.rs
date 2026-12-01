//! `channels.trigger`: detects a rising crossing of a threshold on a channel and produces the
//! `trigger` channel (0 to 1): a pulse of fixed duration, or an attack / hold / release
//! envelope. A retrigger restarts from the current level.

use crate::{Context, Operator, Params, OpResult, operator};

#[derive(Clone, Copy, Default, PartialEq)]
enum Phase {
    #[default]
    Idle,
    Pulse {
        start: f32,
    },
    Attack {
        start: f32,
        from: f32,
    },
    Hold {
        start: f32,
    },
    Release {
        start: f32,
        from: f32,
    },
}

#[derive(Default)]
struct Trigger {
    phase: Phase,
    previous: Option<f32>,
    time: Option<f32>,
}

/// Advances the phase up to time `t` (each transition comes after the previous one).
fn advance(phase: &mut Phase, t: f32, p: &Params<'_>) {
    loop {
        let next = match *phase {
            Phase::Idle => None,
            Phase::Pulse { start } => (t >= start + p.float("duration").max(0.0)).then_some(Phase::Idle),
            Phase::Attack { start, .. } => {
                let a = p.float("attack").max(0.0);
                (t >= start + a).then_some(Phase::Hold { start: start + a })
            }
            Phase::Hold { start } => {
                let m = p.float("hold").max(0.0);
                (t >= start + m).then_some(Phase::Release { start: start + m, from: 1.0 })
            }
            Phase::Release { start, .. } => (t >= start + p.float("release").max(0.0)).then_some(Phase::Idle),
        };
        match next {
            Some(s) => *phase = s,
            None => break,
        }
    }
}

/// Level (0 to 1) of the phase at time `t`, the phase being already up to date.
fn level(phase: Phase, t: f32, p: &Params<'_>) -> f32 {
    let fraction = |start: f32, duration: f32| if duration <= 0.0 { 1.0 } else { ((t - start) / duration).clamp(0.0, 1.0) };
    match phase {
        Phase::Idle => 0.0,
        Phase::Pulse { .. } => 1.0,
        Phase::Attack { start, from } => from + (1.0 - from) * fraction(start, p.float("attack")),
        Phase::Hold { .. } => 1.0,
        Phase::Release { start, from } => from * (1.0 - fraction(start, p.float("release"))),
    }
}

impl Operator for Trigger {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let t = ctx.time;
        if self.time.is_none_or(|prev| t < prev) {
            self.phase = Phase::Idle;
            self.previous = None;
        }
        self.time = Some(t);
        let channel = p.text("channel");
        let value = ctx
            .channel("input", &channel)
            .ok_or_else(|| projekt_i18n::t!("engine.channels.trigger.channel_missing", channel = channel))?;
        let threshold = p.float("threshold");
        advance(&mut self.phase, t, &p);
        if self.previous.is_some_and(|prev| prev < threshold) && value >= threshold {
            let from = level(self.phase, t, &p);
            self.phase = if p.int("mode") == 0 {
                Phase::Pulse { start: t }
            } else {
                Phase::Attack { start: t, from }
            };
            advance(&mut self.phase, t, &p);
        }
        self.previous = Some(value);
        Ok(OpResult::Channels(vec![("trigger".to_string(), level(self.phase, t, &p))]))
    }
}

operator!("channels.trigger", Trigger);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn assert_approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn output(e: &crate::Engine, n: NodeId) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == "trigger").unwrap().1
    }

    /// Constant `x` (0 then 1 at trigger time) linked to the trigger, tracked channel `x`.
    fn setup(g: &mut History, mode: i32) -> (NodeId, NodeId) {
        let c = add_node(g, "channels.constant");
        param(g, c, "channels", ParamValue::Text("x = 0".into()));
        let d = add_node(g, "channels.trigger");
        param(g, d, "channel", ParamValue::Text("x".into()));
        param(g, d, "threshold", ParamValue::Float(0.5));
        crate::tests::int(g, d, "mode", mode);
        link(g, c, d, "input");
        (c, d)
    }

    #[test]
    fn pulse_on_threshold_crossing() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, d) = setup(&mut g, 0);
        param(&mut g, d, "duration", ParamValue::Float(0.25));
        e.evaluate(g.graph(), 0.0, &[d]).unwrap();
        assert_approx_eq(output(&e, d), 0.0);
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        e.evaluate(g.graph(), 1.0, &[d]).unwrap();
        assert_approx_eq(output(&e, d), 1.0);
        e.evaluate(g.graph(), 1.2, &[d]).unwrap();
        assert_approx_eq(output(&e, d), 1.0);
        e.evaluate(g.graph(), 1.25, &[d]).unwrap();
        assert_approx_eq(output(&e, d), 0.0);
    }

    #[test]
    fn attack_hold_release_envelope() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, d) = setup(&mut g, 1);
        param(&mut g, d, "attack", ParamValue::Float(1.0));
        param(&mut g, d, "hold", ParamValue::Float(1.0));
        param(&mut g, d, "release", ParamValue::Float(2.0));
        e.evaluate(g.graph(), 0.0, &[d]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        e.evaluate(g.graph(), 1.0, &[d]).unwrap();
        assert_approx_eq(output(&e, d), 0.0);
        e.evaluate(g.graph(), 1.5, &[d]).unwrap();
        assert_approx_eq(output(&e, d), 0.5);
        e.evaluate(g.graph(), 2.0, &[d]).unwrap();
        assert_approx_eq(output(&e, d), 1.0);
        e.evaluate(g.graph(), 2.5, &[d]).unwrap();
        assert_approx_eq(output(&e, d), 1.0);
        e.evaluate(g.graph(), 3.5, &[d]).unwrap();
        assert_approx_eq(output(&e, d), 0.75);
        e.evaluate(g.graph(), 5.0, &[d]).unwrap();
        assert_approx_eq(output(&e, d), 0.0);
    }

    #[test]
    fn missing_channel_reported() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, d) = setup(&mut g, 0);
        param(&mut g, d, "channel", ParamValue::Text("absent".into()));
        e.evaluate(g.graph(), 0.0, &[d]).unwrap();
        assert!(e.error(d).unwrap().contains("absent"));
    }
}
