//! `channels.clock`: time, beats and bars derived from a tempo (BPM, quarter notes per
//! minute) and a time signature. A beat lasts `60 / tempo * 4 / denominator` seconds.
//! Deterministic as a function of time: no state, so offline export is reproducible.

use crate::{Context, Operator, OpResult, operator};

#[derive(Default)]
struct Clock;

impl Operator for Clock {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let tempo = p.float("tempo").max(f32::MIN_POSITIVE);
        let numerator = p.float("numerator").max(1.0);
        let denominator = p.float("denominator").max(1.0);
        let beat_duration = 60.0 / tempo * 4.0 / denominator;
        let beats = ctx.time / beat_duration;
        let bars = beats / numerator;
        Ok(OpResult::Channels(vec![
            ("time".to_string(), ctx.time),
            ("beat".to_string(), beats),
            ("bar".to_string(), bars),
            ("beat_phase".to_string(), beats.rem_euclid(1.0)),
            ("bar_phase".to_string(), bars.rem_euclid(1.0)),
        ]))
    }
}

operator!("channels.clock", Clock);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn assert_approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn tempo_and_4_4_time_signature() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let h = add_node(&mut g, "channels.clock");
        param(&mut g, h, "tempo", ParamValue::Float(120.0));
        e.evaluate(g.graph(), 1.25, &[h]).unwrap();
        // 120 BPM in 4/4: one beat = 0.5 s, one bar = 2 s.
        assert_approx_eq(channel(&e, h, "time"), 1.25);
        assert_approx_eq(channel(&e, h, "beat"), 2.5);
        assert_approx_eq(channel(&e, h, "bar"), 0.625);
        assert_approx_eq(channel(&e, h, "beat_phase"), 0.5);
        assert_approx_eq(channel(&e, h, "bar_phase"), 0.625);
    }

    #[test]
    fn time_signature_6_8_and_return_to_zero() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let h = add_node(&mut g, "channels.clock");
        param(&mut g, h, "tempo", ParamValue::Float(120.0));
        crate::tests::int(&mut g, h, "numerator", 6);
        crate::tests::int(&mut g, h, "denominator", 8);
        // Eighth note = 0.25 s at 120 BPM; a 6/8 bar = 1.5 s.
        e.evaluate(g.graph(), 0.75, &[h]).unwrap();
        assert_approx_eq(channel(&e, h, "beat"), 3.0);
        assert_approx_eq(channel(&e, h, "bar"), 0.5);
        assert_approx_eq(channel(&e, h, "bar_phase"), 0.5);
        e.evaluate(g.graph(), 0.0, &[h]).unwrap();
        assert_approx_eq(channel(&e, h, "beat_phase"), 0.0);
    }
}
