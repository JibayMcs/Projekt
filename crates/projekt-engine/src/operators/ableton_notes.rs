//! `ableton.notes`: notes played on an Ableton slot (`note` -1 = all).
//! `Envelope` mode (0): rises over `attack`, holds, falls over `release` after the note is released.
//! `Strike` mode (1): 1 on every note, decays over `release` even if the note is held.
//! Channels: `value` (the strongest of the notes), `velocity` and `note` (pitch of that note,
//! -1 if no note is active).

use crate::ableton::slot;
use crate::{Context, LinkSnapshot, Operator, Params, OpResult, operator};

/// Value, velocity and pitch of the dominant note (`(0, 0, -1)` if none).
fn dominant(s: &LinkSnapshot, slot: u8, note: i32, strike: bool, attack: f32, release: f32) -> (f32, f32, f32) {
    let Some(snap) = s.slot(slot) else { return (0.0, 0.0, -1.0) };
    snap.attacks()
        .iter()
        .filter(|a| note < 0 || a.note as i32 == note)
        .map(|a| {
            let height = a.note as i32;
            let value = if strike { s.hit(slot, height, release) } else { s.note(slot, height, attack, release) };
            (value, a.velocity, a.note as f32)
        })
        .fold((0.0, 0.0, -1.0), |best, c| if c.0 > best.0 { c } else { best })
}

#[derive(Default)]
struct Notes;

impl Operator for Notes {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let (value, velocity, height) = match ctx.ableton {
            Some(s) => {
                dominant(s, slot(&p), p.int("note"), p.int("mode") == 1, p.float("attack"), p.float("release"))
            }
            None => (0.0, 0.0, -1.0),
        };
        Ok(OpResult::Channels(vec![
            ("value".to_string(), value),
            ("velocity".to_string(), velocity),
            ("note".to_string(), height),
        ]))
    }
}

operator!("ableton.notes", Notes);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue, registry};
    use std::time::{Duration, Instant};

    fn assert_approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    /// `ableton.notes` node on slot 1, note -1 (all), envelope with 1 s attack and 1 s release.
    fn setup(g: &mut History, mode: i32) -> NodeId {
        let n = add_node(g, "ableton.notes");
        crate::tests::int(g, n, "mode", mode);
        param(g, n, "attack", ParamValue::Float(1.0));
        param(g, n, "release", ParamValue::Float(1.0));
        n
    }

    #[test]
    fn category_and_french_label() {
        let k = registry().get("ableton.notes").unwrap();
        assert_eq!(k.category, "Ableton");
        assert_eq!(k.label, "Ableton notes");
    }

    #[test]
    fn envelope_rises_holds_and_falls() {
        let Some(mut e) = engine() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = setup(&mut g, 0);
        // Note 60 at velocity 0.5 at t=0, released at t=2 s.
        // Only messages that have already arrived at read time are part of the state.
        let state = |readback: Duration| {
            let mut messages = vec![(Duration::ZERO, msg_note(1, 60, 0.5))];
            if readback >= Duration::from_secs(2) {
                messages.push((Duration::from_secs(2), msg_note_off(1, 60)));
            }
            simulated_ableton(t0, &messages, readback)
        };
        e.set_ableton(Some(state(Duration::from_millis(500))));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        // Attack halfway: 0.5 × 0.5 = 0.25; velocity and pitch of the note.
        assert_approx_eq(channel(&e, n, "value"), 0.25);
        assert_approx_eq(channel(&e, n, "velocity"), 0.5);
        assert_approx_eq(channel(&e, n, "note"), 60.0);

        e.set_ableton(Some(state(Duration::from_secs(2) + Duration::from_millis(500))));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        // Released at t=2 s, falls over 1 s: at 2.5 s, peak 0.5 × remaining half 0.5 = 0.25.
        assert_approx_eq(channel(&e, n, "value"), 0.25);
        assert_approx_eq(channel(&e, n, "note"), 60.0);

        e.set_ableton(Some(state(Duration::from_secs(3))));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "value"), 0.0);
        assert_approx_eq(channel(&e, n, "note"), -1.0);
    }

    #[test]
    fn note_and_slot_filter() {
        let Some(mut e) = engine() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = setup(&mut g, 0);
        let state = simulated_ableton(
            t0,
            &[(Duration::ZERO, msg_note(1, 60, 1.0)), (Duration::ZERO, msg_note(2, 64, 1.0))],
            Duration::from_secs(1),
        );
        e.set_ableton(Some(state.clone()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "value"), 1.0);
        // Slot 1 only: note 64 (slot 2) does not show up.
        param(&mut g, n, "note", ParamValue::Int(64));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "value"), 0.0);
        assert_approx_eq(channel(&e, n, "note"), -1.0);
        param(&mut g, n, "note", ParamValue::Int(60));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "value"), 1.0);
        assert_approx_eq(channel(&e, n, "note"), 60.0);
        // Slot 2: note 64 is there, 60 is not.
        param(&mut g, n, "slot", ParamValue::Int(2));
        param(&mut g, n, "note", ParamValue::Int(-1));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "note"), 64.0);
    }

    #[test]
    fn strike_decays_even_if_the_note_is_held() {
        let Some(mut e) = engine() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = setup(&mut g, 1);
        // Strike at velocity 1; the note stays held. Release 1 s.
        let state = simulated_ableton(t0, &[(Duration::ZERO, msg_note(1, 36, 1.0))], Duration::from_millis(250));
        e.set_ableton(Some(state));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "value"), 0.75);
        assert_approx_eq(channel(&e, n, "velocity"), 1.0);
        e.set_ableton(Some(simulated_ableton(t0, &[(Duration::ZERO, msg_note(1, 36, 1.0))], Duration::from_secs(2))));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "value"), 0.0);
    }

    #[test]
    fn without_ableton_state_neutral_values() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = setup(&mut g, 0);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "value"), 0.0);
        assert_approx_eq(channel(&e, n, "velocity"), 0.0);
        assert_approx_eq(channel(&e, n, "note"), -1.0);
        assert!(e.error(n).is_none());
    }
}
