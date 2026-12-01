//! `ableton.presence`: 1 if the Projekt Link plugin of the Ableton slot is connected (last
//! `hello` less than 5 s ago), 0 otherwise. Channel `presence`. Without Ableton state, 0.

use crate::ableton::slot;
use crate::{Context, Operator, Params, OpResult, operator};

#[derive(Default)]
struct Presence;

impl Operator for Presence {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let slot = slot(&ctx.params);
        let present = ctx.ableton.is_some_and(|s| s.present(slot));
        Ok(OpResult::Channels(vec![("presence".to_string(), if present { 1.0 } else { 0.0 })]))
    }
}

operator!("ableton.presence", Presence);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId};
    use std::time::{Duration, Instant};

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn presence_expires_after_five_seconds() {
        let Some(mut e) = engine() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "ableton.presence");
        let state = simulated_ableton(t0, &[(Duration::ZERO, msg_hello(1))], Duration::from_secs(1));
        e.set_ableton(Some(state.clone()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(channel(&e, n, "presence"), 1.0);
        e.set_ableton(Some(projekt_link::LinkSnapshot { at: t0 + Duration::from_secs(6), ..state }));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(channel(&e, n, "presence"), 0.0);
    }

    #[test]
    fn without_ableton_state_absent() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "ableton.presence");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(channel(&e, n, "presence"), 0.0);
    }
}
