//! `ableton.level`: RMS and peak levels of an Ableton slot (channels `rms` and `peak`, 0 to 1).
//! Without Ableton state, they are 0.

use crate::ableton::slot;
use crate::{Context, Operator, Params, OpResult, operator};

#[derive(Default)]
struct Level;

impl Operator for Level {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let slot = slot(&ctx.params);
        let (rms, peak) = ctx.ableton.map_or((0.0, 0.0), |s| (s.level_rms(slot), s.level_peak(slot)));
        Ok(OpResult::Channels(vec![("rms".to_string(), rms), ("peak".to_string(), peak)]))
    }
}

operator!("ableton.level", Level);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId};
    use std::time::{Duration, Instant};

    fn assert_approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn rms_and_peak_of_the_slot() {
        let Some(mut e) = engine() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "ableton.level");
        crate::tests::int(&mut g, n, "slot", 2);
        let state = simulated_ableton(t0, &[(Duration::ZERO, msg_level(2, 0.2, 0.9))], Duration::ZERO);
        e.set_ableton(Some(state));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "rms"), 0.2);
        assert_approx_eq(channel(&e, n, "peak"), 0.9);
        // Another slot is silent.
        crate::tests::int(&mut g, n, "slot", 1);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "rms"), 0.0);
        assert_approx_eq(channel(&e, n, "peak"), 0.0);
    }

    #[test]
    fn without_ableton_state_neutral_values() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "ableton.level");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "rms"), 0.0);
        assert_approx_eq(channel(&e, n, "peak"), 0.0);
    }
}
