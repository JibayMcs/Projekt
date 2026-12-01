//! `ableton.macros`: the eight macros of an Ableton slot (channels `macro1` to `macro8`, 0 to 1).
//! Without Ableton state, they are 0.

use crate::ableton::slot;
use crate::{Context, Operator, Params, OpResult, operator};

#[derive(Default)]
struct Macros;

impl Operator for Macros {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let slot = slot(&ctx.params);
        let channels = (1..=8u8)
            .map(|i| {
                let v = ctx.ableton.map_or(0.0, |s| s.macro_value(slot, i));
                (format!("macro{i}"), v)
            })
            .collect();
        Ok(OpResult::Channels(channels))
    }
}

operator!("ableton.macros", Macros);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, registry};
    use std::time::{Duration, Instant};

    fn assert_approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn eight_macros_of_the_chosen_slot() {
        let Some(mut e) = engine() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "ableton.macros");
        crate::tests::int(&mut g, n, "slot", 3);
        let state = simulated_ableton(
            t0,
            &[
                (Duration::ZERO, msg_macro(3, 1, 0.2)),
                (Duration::ZERO, msg_macro(3, 8, 0.75)),
                (Duration::ZERO, msg_macro(2, 4, 0.9)),
            ],
            Duration::from_millis(10),
        );
        e.set_ableton(Some(state));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "macro1"), 0.2);
        assert_approx_eq(channel(&e, n, "macro2"), 0.0);
        assert_approx_eq(channel(&e, n, "macro8"), 0.75);
        // Slot 2 was not read: its macro 4 does not show up on slot 3.
        assert_approx_eq(channel(&e, n, "macro4"), 0.0);
        assert_eq!(e.channels(n).len(), 8);
        // Changing slot changes the values.
        crate::tests::int(&mut g, n, "slot", 2);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "macro4"), 0.9);
        assert_approx_eq(channel(&e, n, "macro8"), 0.0);
    }

    #[test]
    fn ableton_category() {
        assert_eq!(registry().get("ableton.macros").unwrap().category, "Ableton");
    }

    #[test]
    fn without_ableton_state_neutral_values() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "ableton.macros");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.channels(n).len(), 8);
        assert!(e.channels(n).iter().all(|(_, v)| *v == 0.0));
    }
}
