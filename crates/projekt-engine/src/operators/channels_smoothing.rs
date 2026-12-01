//! `channels.smoothing`: rise and fall lag (time constants, in seconds), then a first-order
//! low-pass filter. The state (previous value of each channel) lives in the operator; when time
//! goes backwards, the smoothing restarts from the input value.

use std::f32::consts::TAU;

use crate::{Context, Operator, Params, OpResult, operator};

#[derive(Clone)]
struct ChannelState {
    name: String,
    lag: f32,
    low: f32,
}

#[derive(Default)]
struct Smoothing {
    state: Vec<ChannelState>,
    time: Option<f32>,
}

fn rise_fall_lag(params: &Params<'_>) -> (f32, f32) {
    (params.float("rise").max(0.0), params.float("fall").max(0.0))
}

impl Operator for Smoothing {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let (rise, fall) = rise_fall_lag(&ctx.params);
        let low_pass = ctx.params.float("low_pass").max(0.0);
        let reset = self.time.is_none_or(|t| ctx.time < t);
        let dt = match self.time {
            Some(t) if !reset => ctx.time - t,
            _ => 0.0,
        };
        let mut new_state = Vec::new();
        let mut output = Vec::new();
        for (name, target) in ctx.channels("input") {
            let previous = if reset { None } else { self.state.iter().find(|e| &e.name == name) };
            let (lag, low) = match previous {
                None => (*target, *target),
                Some(e) => {
                    let tau = if *target > e.lag { rise } else { fall };
                    let lag = if tau <= 0.0 { *target } else { e.lag + (target - e.lag) * (1.0 - (-dt / tau).exp()) };
                    let low = if low_pass > 0.0 {
                        let alpha = 1.0 - (-TAU * low_pass * dt).exp();
                        e.low + (lag - e.low) * alpha
                    } else {
                        lag
                    };
                    (lag, low)
                }
            };
            new_state.push(ChannelState { name: name.clone(), lag, low });
            output.push((name.clone(), low));
        }
        self.state = new_state;
        self.time = Some(ctx.time);
        Ok(OpResult::Channels(output))
    }
}

operator!("channels.smoothing", Smoothing);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn assert_approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: projekt_graph::NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn rise_lag_follows_the_time_constant() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
        let l = add_node(&mut g, "channels.smoothing");
        param(&mut g, l, "rise", ParamValue::Float(1.0));
        link(&mut g, c, l, "input");
        e.evaluate(g.graph(), 0.0, &[l]).unwrap();
        assert_approx_eq(channel(&e, l, "x"), 0.0);
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        e.evaluate(g.graph(), 1.0, &[l]).unwrap();
        assert_approx_eq(channel(&e, l, "x"), 1.0 - (-1.0f32).exp());
        e.evaluate(g.graph(), 2.0, &[l]).unwrap();
        assert_approx_eq(channel(&e, l, "x"), 1.0 - (-2.0f32).exp());
    }

    #[test]
    fn fall_lag_distinct_from_rise() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        let l = add_node(&mut g, "channels.smoothing");
        param(&mut g, l, "rise", ParamValue::Float(0.0));
        param(&mut g, l, "fall", ParamValue::Float(2.0));
        link(&mut g, c, l, "input");
        e.evaluate(g.graph(), 0.0, &[l]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
        e.evaluate(g.graph(), 2.0, &[l]).unwrap();
        assert_approx_eq(channel(&e, l, "x"), (-1.0f32).exp());
    }

    #[test]
    fn first_order_low_pass() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
        let l = add_node(&mut g, "channels.smoothing");
        param(&mut g, l, "low_pass", ParamValue::Float(1.0));
        link(&mut g, c, l, "input");
        e.evaluate(g.graph(), 0.0, &[l]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        e.evaluate(g.graph(), 0.1, &[l]).unwrap();
        assert_approx_eq(channel(&e, l, "x"), 1.0 - (-0.2 * std::f32::consts::PI).exp());
    }

    /// Same duration (1 s) evaluated at 30, 60 and 144 fps: same value (the smoothing depends on
    /// elapsed time, not on the number of frames).
    #[test]
    fn same_result_at_30_60_and_144_frames_per_second() {
        let Some(mut e) = engine() else { return };
        let mut results = Vec::new();
        for frame_rate in [30u32, 60, 144] {
            let mut g = History::new(Graph::new());
            let c = add_node(&mut g, "channels.constant");
            param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
            let l = add_node(&mut g, "channels.smoothing");
            param(&mut g, l, "rise", ParamValue::Float(1.0));
            param(&mut g, l, "low_pass", ParamValue::Float(0.5));
            link(&mut g, c, l, "input");
            // Start at 0: the initial value is the input, so we start on x = 0.
            param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
            e.evaluate(g.graph(), 0.0, &[l]).unwrap();
            param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
            for i in 1..=frame_rate {
                e.evaluate(g.graph(), i as f32 / frame_rate as f32, &[l]).unwrap();
            }
            results.push(channel(&e, l, "x"));
        }
        // Tolerance of one hundredth: the low-pass is discretized, its error stays on the order of the step.
        for (frame_rate, r) in [30, 60, 144].iter().zip(&results) {
            assert!((r - results[1]).abs() < 1e-2, "{frame_rate} i/s : {r}, 60 i/s : {}", results[1]);
        }
    }
}
