//! `ableton.transport`: playback, tempo, position and phases of Live's transport.
//! Channels: `playing` (0/1), `bpm`, `beats` (position in quarter notes), `beat` and `bar`
//! (phases from 0 to 1 within the quarter note and within the bar), `pulse` (1 on every beat,
//! decays over `release`).
//! Without Ableton state, all channels are 0.

use crate::{Context, Operator, Params, OpResult, operator};

const CHANNELS: [&str; 6] = ["playing", "bpm", "beats", "beat", "bar", "pulse"];

#[derive(Default)]
struct Transport;

impl Operator for Transport {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let values = match ctx.ableton {
            Some(s) => {
                let t = s.transport();
                [
                    if t.playing { 1.0 } else { 0.0 },
                    t.bpm,
                    s.position() as f32,
                    s.beat(),
                    s.bar(),
                    s.pulse(ctx.params.float("release")),
                ]
            }
            None => [0.0; 6],
        };
        Ok(OpResult::Channels(CHANNELS.iter().zip(values).map(|(name, v)| (name.to_string(), v)).collect()))
    }
}

operator!("ableton.transport", Transport);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};
    use std::time::{Duration, Instant};

    fn assert_approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn simulated_transport_with_phases_and_pulse() {
        let Some(mut e) = engine() else { return };
        let t0 = Instant::now();
        // 120 BPM, 4/4, playing from position 10 quarter notes.
        let state =
            simulated_ableton(t0, &[(Duration::ZERO, msg_transport(true, 120.0, 10.0, 4, 4))], Duration::from_millis(250));
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "ableton.transport");
        param(&mut g, n, "release", ParamValue::Float(0.5));
        e.set_ableton(Some(state));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        // 250 ms later: at 120 BPM a quarter note lasts 0.5 s, so position 10.5 quarter notes.
        assert_approx_eq(channel(&e, n, "playing"), 1.0);
        assert_approx_eq(channel(&e, n, "bpm"), 120.0);
        assert_approx_eq(channel(&e, n, "beats"), 10.5);
        assert_approx_eq(channel(&e, n, "beat"), 0.5);
        // Bar of 4 quarter notes: 10.5 / 4 = 2.625 bars, phase 0.625.
        assert_approx_eq(channel(&e, n, "bar"), 0.625);
        // Pulse: 0.25 s into the quarter note (0.5 s), release 0.5 s => 0.5.
        assert_approx_eq(channel(&e, n, "pulse"), 0.5);
    }

    #[test]
    fn stopped_transport_without_extrapolation() {
        let Some(mut e) = engine() else { return };
        let t0 = Instant::now();
        let state =
            simulated_ableton(t0, &[(Duration::ZERO, msg_transport(false, 90.0, 6.0, 3, 4))], Duration::from_secs(3));
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "ableton.transport");
        e.set_ableton(Some(state));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "playing"), 0.0);
        assert_approx_eq(channel(&e, n, "beats"), 6.0);
        assert_approx_eq(channel(&e, n, "beat"), 0.0);
        // Bar of 3 quarter notes: 6 / 3 = 2 whole bars.
        assert_approx_eq(channel(&e, n, "bar"), 0.0);
        // Stopped on a beat (whole position), the pulse is 1.
        assert_approx_eq(channel(&e, n, "pulse"), 1.0);
    }

    #[test]
    fn without_ableton_state_neutral_values() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "ableton.transport");
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        for name in ["playing", "bpm", "beats", "beat", "bar", "pulse"] {
            assert_approx_eq(channel(&e, n, name), 0.0);
        }
        assert!(e.error(n).is_none());
    }

    #[test]
    fn new_state_recomputes_at_identical_time() {
        let Some(mut e) = engine() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "ableton.transport");
        e.set_ableton(Some(simulated_ableton(
            t0,
            &[(Duration::ZERO, msg_transport(true, 120.0, 0.0, 4, 4))],
            Duration::ZERO,
        )));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "bpm"), 120.0);
        // Same time, new state: the node must be recomputed.
        e.set_ableton(Some(simulated_ableton(
            t0,
            &[(Duration::ZERO, msg_transport(true, 140.0, 0.0, 4, 4))],
            Duration::ZERO,
        )));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "bpm"), 140.0);
    }
}
