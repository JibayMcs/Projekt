//! `channels.delay`: each channel is output late, by a time in seconds or in beats (beats are
//! converted with the project tempo). Samples are kept in a bounded buffer and interpolated
//! linearly. Before the buffer covers the delay, the first value is output. When time goes
//! backwards, or the channel names change, the buffer restarts.

use std::collections::VecDeque;

use crate::{Context, OpResult, Operator, Params, operator};

/// Longest delay, in seconds (the parameter range is the same).
const MAX_DELAY: f32 = 60.0;
/// Most samples kept: at 240 frames per second, this covers the longest delay.
const CAPACITY: usize = 16384;

#[derive(Default)]
struct Delay {
    names: Vec<String>,
    /// (time, values in the order of `names`), oldest first.
    samples: VecDeque<(f32, Vec<f32>)>,
    time: Option<f32>,
}

/// Delay in seconds, from the `mode` parameter (0: seconds, 1: beats).
fn delay_seconds(params: &Params<'_>) -> f32 {
    let seconds = if params.int("mode") == 1 {
        let tempo = params.float("tempo").max(1.0);
        params.float("beats") * 60.0 / tempo
    } else {
        params.float("delay")
    };
    seconds.clamp(0.0, MAX_DELAY)
}

/// Value of each channel at `target`, linearly interpolated between the two surrounding samples.
fn sample_at(samples: &VecDeque<(f32, Vec<f32>)>, target: f32) -> Vec<f32> {
    let (first, last) = match (samples.front(), samples.back()) {
        (Some(first), Some(last)) => (first, last),
        _ => return Vec::new(),
    };
    if target <= first.0 {
        return first.1.clone();
    }
    if target >= last.0 {
        return last.1.clone();
    }
    // Pruning keeps the sample just before `target` at the front, so the second one is after it.
    let (t0, v0) = &samples[0];
    let (t1, v1) = &samples[1];
    let alpha = (target - t0) / (t1 - t0);
    v0.iter().zip(v1).map(|(a, b)| a + (b - a) * alpha).collect()
}

/// Adds a sample (replacing the last one if it has the same time), keeps the buffer within
/// `CAPACITY`, and drops the samples older than the one just before `target`.
fn record(samples: &mut VecDeque<(f32, Vec<f32>)>, time: f32, values: Vec<f32>, target: f32) {
    match samples.back_mut() {
        Some(last) if last.0 == time => last.1 = values,
        _ => samples.push_back((time, values)),
    }
    while samples.len() > CAPACITY {
        samples.pop_front();
    }
    while samples.len() >= 2 && samples[1].0 <= target {
        samples.pop_front();
    }
}

impl Operator for Delay {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let input = ctx.channels("input");
        let names: Vec<String> = input.iter().map(|(n, _)| n.clone()).collect();
        let values: Vec<f32> = input.iter().map(|(_, v)| *v).collect();
        let reset = names != self.names || self.time.is_none_or(|t| ctx.time < t);
        if reset {
            self.samples.clear();
            self.names = names.clone();
        }
        self.time = Some(ctx.time);
        let target = ctx.time - delay_seconds(&ctx.params);
        record(&mut self.samples, ctx.time, values, target);
        let output = sample_at(&self.samples, target);
        Ok(OpResult::Channels(names.into_iter().zip(output).collect()))
    }
}

operator!("channels.delay", Delay);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn channel(e: &crate::Engine, n: projekt_graph::NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    /// Feeds `x = t` at each step of 0.1 s, with a delay of 0.5 s.
    #[test]
    fn ramp_comes_out_half_a_second_late() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        let d = add_node(&mut g, "channels.delay");
        param(&mut g, d, "delay", ParamValue::Float(0.5));
        link(&mut g, c, d, "input");
        for i in 0..=20 {
            let t = i as f32 * 0.1;
            param(&mut g, c, "channels", ParamValue::Text(format!("x = {t}")));
            e.evaluate(g.graph(), t, &[d]).unwrap();
            let expected = (t - 0.5).max(0.0);
            // Before 0.5 s the buffer is too short: the first value (0) comes out.
            assert!((channel(&e, d, "x") - expected).abs() < 1e-3, "t={t}: {} != {expected}", channel(&e, d, "x"));
        }
    }

    #[test]
    fn beats_convert_with_the_tempo() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        let d = add_node(&mut g, "channels.delay");
        param(&mut g, d, "mode", ParamValue::Int(1));
        param(&mut g, d, "beats", ParamValue::Float(2.0));
        param(&mut g, d, "tempo", ParamValue::Float(120.0)); // 2 beats = 1 s
        link(&mut g, c, d, "input");
        for i in 0..=30 {
            let t = i as f32 * 0.1;
            param(&mut g, c, "channels", ParamValue::Text(format!("x = {t}")));
            e.evaluate(g.graph(), t, &[d]).unwrap();
        }
        assert!((channel(&e, d, "x") - 2.0).abs() < 1e-3, "{}", channel(&e, d, "x"));
    }

    /// The buffer never exceeds its capacity, and keeps the sample just before the target.
    #[test]
    fn buffer_stays_bounded() {
        let mut samples = VecDeque::new();
        for i in 0..(CAPACITY * 2) {
            record(&mut samples, i as f32 / 240.0, vec![1.0], 0.0);
            assert!(samples.len() <= CAPACITY);
        }
        // Target at time 0: nothing older than the first sample is needed.
        let mut samples = VecDeque::new();
        for i in 0..10 {
            record(&mut samples, i as f32, vec![i as f32], 4.5);
        }
        assert_eq!(samples.front().map(|s| s.0), Some(4.0));
        assert_eq!(sample_at(&samples, 4.5), vec![4.5]);
    }
}
