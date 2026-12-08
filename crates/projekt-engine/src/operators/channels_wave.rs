//! `channels.wave`: oscillator (sine, triangle, square, sawtooth, pulse) giving
//! `offset + amplitude * shape`. Shapes go from -1 to 1, except the pulse (1 during `width` of
//! the cycle, 0 otherwise).
//!
//! Unlike `value.lfo` and `channels.pattern`, which compute `time * frequency`, a change of
//! `frequency` or `tempo` does not make the phase jump (`channels.noise` is not periodic).
//!
//! `sync`: project time (`frequency` in Hz), project tempo or Ableton (`frequency` in cycles per
//! beat). With Ableton the phase is locked to the beat position of the transport. In the other
//! modes the phase is `time * rate` with a shift that absorbs the rate changes: it is exact at a
//! constant rate whatever the frame rate, so an offline render is reproducible.

use std::f64::consts::TAU;

use crate::{Context, OpResult, Operator, operator};

/// Choices of `sync`.
const PROJECT_TEMPO: i32 = 1;
const ABLETON: i32 = 2;

/// Choices of `shape` (0 is the sine).
const TRIANGLE: i32 = 1;
const SQUARE: i32 = 2;
const SAWTOOTH: i32 = 3;
const PULSE: i32 = 4;

#[derive(Default)]
struct Wave {
    /// Time and rate (cycles per second) of the previous evaluation.
    previous: Option<(f64, f64)>,
    /// Cycles added to `time * rate` to keep the phase continuous.
    shift: f64,
}

/// Value of the shape at `phase` (0 to 1).
fn shape(kind: i32, phase: f64, width: f64) -> f64 {
    match kind {
        // In phase with the sine: 0 at the start, 1 at a quarter.
        TRIANGLE => 1.0 - 4.0 * ((phase + 0.25).fract() - 0.5).abs(),
        SQUARE => {
            if phase < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        SAWTOOTH => 2.0 * phase - 1.0,
        PULSE => {
            if phase < width {
                1.0
            } else {
                0.0
            }
        }
        _ => (phase * TAU).sin(),
    }
}

impl Operator for Wave {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let time = f64::from(ctx.time);
        let frequency = f64::from(p.float("frequency"));
        let sync = p.int("sync");
        let cycles = if sync == ABLETON {
            *self = Wave::default();
            ctx.ableton.map_or(0.0, |s| s.position()) * frequency
        } else {
            let rate = if sync == PROJECT_TEMPO { frequency * f64::from(p.float("tempo")) / 60.0 } else { frequency };
            match self.previous {
                Some((before, old_rate)) if time >= before => self.shift += before * (old_rate - rate),
                _ => self.shift = 0.0,
            }
            self.shift = self.shift.rem_euclid(1.0);
            self.previous = Some((time, rate));
            time * rate + self.shift
        };
        let mut phase = (cycles + f64::from(p.float("phase"))).rem_euclid(1.0);
        // A rounding error must not leave the phase at the very end of a finished cycle.
        if phase > 1.0 - 1e-6 {
            phase = 0.0;
        }
        let value = shape(p.int("shape"), phase, f64::from(p.float("width")));
        let wave = f64::from(p.float("offset")) + f64::from(p.float("amplitude")) * value;
        Ok(OpResult::Channels(vec![("wave".to_string(), wave as f32), ("phase".to_string(), phase as f32)]))
    }
}

operator!("channels.wave", Wave);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn assert_approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn shapes_at_known_phases() {
        for (kind, phase, expected) in [
            (0, 0.25, 1.0),
            (TRIANGLE, 0.0, 0.0),
            (TRIANGLE, 0.25, 1.0),
            (TRIANGLE, 0.75, -1.0),
            (SQUARE, 0.4, 1.0),
            (SQUARE, 0.6, -1.0),
            (SAWTOOTH, 0.75, 0.5),
            (PULSE, 0.05, 1.0),
            (PULSE, 0.5, 0.0),
        ] {
            let value = shape(kind, phase, 0.1);
            assert!((value - expected).abs() < 1e-9, "shape {kind} at {phase}: {value}");
        }
    }

    #[test]
    fn amplitude_offset_phase_and_project_tempo() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.wave");
        crate::tests::int(&mut g, n, "sync", PROJECT_TEMPO);
        param(&mut g, n, "frequency", ParamValue::Float(0.25));
        param(&mut g, n, "tempo", ParamValue::Float(120.0));
        param(&mut g, n, "amplitude", ParamValue::Float(2.0));
        param(&mut g, n, "offset", ParamValue::Float(3.0));
        // One cycle every four beats, two seconds at 120 BPM.
        e.evaluate(g.graph(), 0.5, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "wave"), 5.0);
        param(&mut g, n, "phase", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 0.5, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "wave"), 1.0);
    }

    #[test]
    fn frequency_change_keeps_the_phase_at_any_frame_rate() {
        let Some(mut e) = engine() else { return };
        for frame_rate in [30u32, 60, 144] {
            let mut g = History::new(Graph::new());
            let n = add_node(&mut g, "channels.wave");
            param(&mut g, n, "frequency", ParamValue::Float(0.3));
            for i in 0..=frame_rate {
                e.evaluate(g.graph(), i as f32 / frame_rate as f32, &[n]).unwrap();
            }
            assert_approx_eq(channel(&e, n, "phase"), 0.3);
            param(&mut g, n, "frequency", ParamValue::Float(0.5));
            for i in frame_rate + 1..=2 * frame_rate {
                e.evaluate(g.graph(), i as f32 / frame_rate as f32, &[n]).unwrap();
            }
            // 0.3 cycle during the first second, 0.5 during the second one.
            assert_approx_eq(channel(&e, n, "phase"), 0.8);
        }
    }

    #[test]
    fn locked_to_ableton_beats() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.wave");
        crate::tests::int(&mut g, n, "sync", ABLETON);
        param(&mut g, n, "frequency", ParamValue::Float(0.5));
        e.set_ableton(Some(simulated_ableton(
            std::time::Instant::now(),
            &[(std::time::Duration::ZERO, msg_transport(false, 120.0, 2.5, 4, 4))],
            std::time::Duration::ZERO,
        )));
        e.evaluate(g.graph(), 9.0, &[n]).unwrap();
        // 2.5 beats at half a cycle per beat: 1.25 cycles.
        assert_approx_eq(channel(&e, n, "phase"), 0.25);
        assert_approx_eq(channel(&e, n, "wave"), 1.0);
    }
}
