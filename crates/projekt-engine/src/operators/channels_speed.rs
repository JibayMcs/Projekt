//! `channels.speed`: integrates each input channel over time (the input is read as a speed, in
//! units per second), trapezoidal rule on the `dt` steps.
//!
//! `limit`: none, clamp, loop or mirror between `min` and `max`. A clamped value leaves its bound
//! as soon as the speed changes sign. A rising edge of `reset_button`, or a rising crossing of
//! `reset_threshold` by `reset_channel` of the optional `reset` input, puts every channel back to
//! `initial`. A channel starts at `initial`; when time goes backwards the node starts over.

use super::channels_limit::fold;
use crate::{Context, OpResult, Operator, Params, operator};

/// Choices of `limit`.
const NONE: i32 = 0;
const CLAMP: i32 = 1;
const LOOP: i32 = 2;

struct Channel {
    name: String,
    /// Integral before the limits (kept within one period when looping or mirroring).
    total: f64,
    speed: f32,
}

#[derive(Default)]
struct Speed {
    channels: Vec<Channel>,
    time: Option<f32>,
    previous_button: bool,
    previous_reset: Option<f32>,
}

/// Bounds the stored integral, and returns it with the value to output.
fn limited(total: f64, p: &Params<'_>) -> (f64, f32) {
    let (a, b) = (p.float("min"), p.float("max"));
    let (lo, hi) = (a.min(b), a.max(b));
    let span = f64::from(hi - lo);
    match p.int("limit") {
        NONE => (total, total as f32),
        CLAMP => {
            let v = total.clamp(f64::from(lo), f64::from(hi));
            (v, v as f32)
        }
        _ if span <= 0.0 => (f64::from(lo), lo),
        mode => {
            let period = if mode == LOOP { span } else { 2.0 * span };
            let wrapped = f64::from(lo) + (total - f64::from(lo)).rem_euclid(period);
            // `fold` numbers its modes from clamp = 0.
            (wrapped, fold(wrapped as f32, lo, hi, mode - 1))
        }
    }
}

impl Operator for Speed {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        if self.time.is_none_or(|prev| ctx.time < prev) {
            *self = Speed::default();
        }
        self.time = Some(ctx.time);

        let button = p.bool("reset_button");
        let mut reset = button && !self.previous_button;
        self.previous_button = button;
        if ctx.input("reset").is_some() {
            let name = p.text("reset_channel");
            let value = ctx
                .channel("reset", &name)
                .ok_or_else(|| projekt_i18n::t!("engine.channels.speed.reset_channel_missing", channel = name))?;
            let threshold = p.float("reset_threshold");
            reset |= value >= threshold && self.previous_reset.is_some_and(|prev| prev < threshold);
            self.previous_reset = Some(value);
        }

        let initial = f64::from(p.float("initial"));
        let dt = f64::from(ctx.dt);
        let mut next = Vec::new();
        let mut output = Vec::new();
        for (name, speed) in ctx.channels("input") {
            let previous = self.channels.iter().find(|c| &c.name == name);
            let total = match previous {
                Some(c) if !reset => c.total + 0.5 * f64::from(c.speed + speed) * dt,
                _ => initial,
            };
            let (total, value) = limited(total, &p);
            next.push(Channel { name: name.clone(), total, speed: *speed });
            output.push((name.clone(), value));
        }
        self.channels = next;
        Ok(OpResult::Channels(output))
    }
}

operator!("channels.speed", Speed);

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

    fn setup(g: &mut History, channels: &str) -> (NodeId, NodeId) {
        let c = add_node(g, "channels.constant");
        param(g, c, "channels", ParamValue::Text(channels.into()));
        let n = add_node(g, "channels.speed");
        link(g, c, n, "input");
        (c, n)
    }

    /// Evaluates at `frame_rate` from 0 up to `seconds`.
    fn run(e: &mut crate::Engine, g: &History, n: NodeId, frame_rate: u32, seconds: u32) {
        for i in 0..=seconds * frame_rate {
            e.evaluate(g.graph(), i as f32 / frame_rate as f32, &[n]).unwrap();
        }
    }

    #[test]
    fn integrates_each_channel_at_any_frame_rate() {
        let Some(mut e) = engine() else { return };
        for frame_rate in [30u32, 60, 144] {
            let mut g = History::new(Graph::new());
            let (_, n) = setup(&mut g, "x = 2\ny = -0.5");
            run(&mut e, &g, n, frame_rate, 3);
            assert_approx_eq(channel(&e, n, "x"), 6.0);
            assert_approx_eq(channel(&e, n, "y"), -1.5);
        }
    }

    #[test]
    fn clamp_loop_and_mirror_limits() {
        let Some(mut e) = engine() else { return };
        // 1.25 units travelled between 0 and 1.
        for (limit, expected) in [(1, 1.0), (2, 0.25), (3, 0.75)] {
            let mut g = History::new(Graph::new());
            let (_, n) = setup(&mut g, "x = 0.25");
            crate::tests::int(&mut g, n, "limit", limit);
            run(&mut e, &g, n, 60, 5);
            assert_approx_eq(channel(&e, n, "x"), expected);
        }
    }

    #[test]
    fn reset_button_goes_back_to_the_initial_value() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, n) = setup(&mut g, "x = 1");
        param(&mut g, n, "initial", ParamValue::Float(10.0));
        run(&mut e, &g, n, 60, 2);
        assert_approx_eq(channel(&e, n, "x"), 12.0);
        param(&mut g, n, "reset_button", ParamValue::Bool(true));
        e.evaluate(g.graph(), 2.5, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "x"), 10.0);
        e.evaluate(g.graph(), 3.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "x"), 10.5);
    }

    #[test]
    fn reset_channel_and_missing_channel() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, n) = setup(&mut g, "x = 1");
        let r = add_node(&mut g, "channels.constant");
        param(&mut g, r, "channels", ParamValue::Text("reset = 0".into()));
        link(&mut g, r, n, "reset");
        run(&mut e, &g, n, 60, 1);
        param(&mut g, r, "channels", ParamValue::Text("reset = 1".into()));
        e.evaluate(g.graph(), 1.5, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "x"), 0.0);
        param(&mut g, n, "reset_channel", ParamValue::Text("absent".into()));
        e.evaluate(g.graph(), 1.6, &[n]).unwrap();
        assert!(e.error(n).unwrap().contains("absent"));
    }
}
