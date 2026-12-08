//! `channels.cue`: the cue list as channels, and its triggers.
//!
//! Channels: `cue` (number of the current cue, 1 for the first, 0 before the first GO),
//! `progress` (progress of the fade in time, 0 to 1, 1 at rest), `fading` (1 during a fade) and
//! `count` (number of cues). The state comes from the application ([`crate::Engine::set_cue_status`]).
//!
//! Triggers: a rising crossing of `threshold` by the `next` or `previous` parameter (a slider, or
//! a channel bound to it) or by the `next_channel` / `previous_channel` channels of the optional
//! input (a MIDI controller or note through `channels.midi_in`, a `channels.keyboard` key...)
//! asks for the next or the previous cue ([`crate::Engine::take_cue_requests`]). The first frame
//! only remembers the levels: opening a project never fires a cue.

use crate::cues::CueAction;
use crate::{Context, OpResult, Operator, Params, operator};

/// Last level of each trigger source.
#[derive(Default)]
struct Edges {
    next: Option<f32>,
    previous: Option<f32>,
}

/// True on a rising crossing of `threshold` between `before` and `now`.
fn rising(before: Option<f32>, now: f32, threshold: f32) -> bool {
    before.is_some_and(|b| b < threshold) && now >= threshold
}

#[derive(Default)]
struct Cue {
    params: Edges,
    input: Edges,
}

impl Cue {
    fn levels(ctx: &Context<'_>, p: &Params<'_>) -> ((f32, f32), (Option<f32>, Option<f32>)) {
        let params = (p.float("next"), p.float("previous"));
        let input = (ctx.channel("input", &p.text("next_channel")), ctx.channel("input", &p.text("previous_channel")));
        (params, input)
    }
}

impl Operator for Cue {
    /// The channels follow the cue list, which lives outside the graph: read on every frame.
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let threshold = p.float("threshold");
        let ((next, previous), (next_in, previous_in)) = Self::levels(ctx, &p);
        let mut asked = Vec::new();
        if rising(self.params.next, next, threshold) || next_in.is_some_and(|v| rising(self.input.next, v, threshold)) {
            asked.push(CueAction::Next);
        }
        if rising(self.params.previous, previous, threshold) || previous_in.is_some_and(|v| rising(self.input.previous, v, threshold)) {
            asked.push(CueAction::Previous);
        }
        self.params = Edges { next: Some(next), previous: Some(previous) };
        self.input = Edges { next: next_in, previous: previous_in };
        for a in asked {
            ctx.request_cue(a);
        }
        let s = ctx.cue_status();
        Ok(OpResult::Channels(vec![
            ("cue".to_string(), s.current.map_or(0.0, |i| (i + 1) as f32)),
            ("progress".to_string(), s.progress),
            ("fading".to_string(), if s.fading { 1.0 } else { 0.0 }),
            ("count".to_string(), s.count as f32),
        ]))
    }
}

operator!("channels.cue", Cue);

#[cfg(test)]
mod tests {
    use crate::cues::{CueAction, CueStatus};
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn publishes_the_status_and_asks_on_rising_edges() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("next = 0".into()));
        let cue = add_node(&mut g, "channels.cue");
        link(&mut g, c, cue, "input");
        e.set_cue_status(CueStatus { current: Some(2), progress: 0.25, fading: true, count: 5 });
        e.evaluate(g.graph(), 0.0, &[cue]).unwrap();
        assert_eq!(channel(&e, cue, "cue"), 3.0);
        assert_eq!(channel(&e, cue, "progress"), 0.25);
        assert_eq!(channel(&e, cue, "fading"), 1.0);
        assert_eq!(channel(&e, cue, "count"), 5.0);
        assert!(e.take_cue_requests().is_empty(), "the first frame never fires");
        // Rising edge of the input channel: next.
        param(&mut g, c, "channels", ParamValue::Text("next = 1".into()));
        e.evaluate(g.graph(), 0.1, &[cue]).unwrap();
        assert_eq!(e.take_cue_requests(), vec![CueAction::Next]);
        // Held: nothing more.
        e.evaluate(g.graph(), 0.2, &[cue]).unwrap();
        assert!(e.take_cue_requests().is_empty());
        // Rising edge of the `previous` parameter.
        param(&mut g, cue, "previous", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.3, &[cue]).unwrap();
        assert_eq!(e.take_cue_requests(), vec![CueAction::Previous]);
    }

    /// A fade gives its values to the engine without touching the graph: the node is recomputed
    /// with them, then with the graph's once the overrides are gone.
    #[test]
    fn overrides_replace_the_graph_values_while_they_last() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "texture.color");
        param(&mut g, c, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        let mut o = crate::cues::ParamOverrides::new();
        o.entry(c).or_default().insert("color".into(), ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        e.set_param_overrides(&o);
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert_eq!(e.read_rgba8(c).unwrap().get_pixel(0, 0).0, [0, 0, 255, 255]);
        e.set_param_overrides(&crate::cues::ParamOverrides::new());
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert_eq!(e.read_rgba8(c).unwrap().get_pixel(0, 0).0, [255, 0, 0, 255]);
    }
}
