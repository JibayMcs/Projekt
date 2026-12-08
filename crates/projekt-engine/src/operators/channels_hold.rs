//! `channels.hold`: copies the input channels when the trigger channel crosses `threshold`
//! upwards (or on a rising edge of the `sample` button), and keeps these values until the next
//! trigger.
//!
//! The trigger channel is read from the optional `trigger` input, or from the main input when it
//! is not connected. Before the first trigger, each channel keeps the first value it had. When
//! time goes backwards the node starts over.

use crate::{Context, OpResult, Operator, Params, operator};

#[derive(Default)]
struct Hold {
    held: Vec<(String, f32)>,
    time: Option<f32>,
    previous: Option<f32>,
    previous_button: bool,
}

impl Operator for Hold {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        if self.time.is_none_or(|prev| ctx.time < prev) {
            *self = Hold::default();
        }
        self.time = Some(ctx.time);

        let port = if ctx.input("trigger").is_some() { "trigger" } else { "input" };
        let name = p.text("channel");
        let button = p.bool("sample");
        let pressed = button && !self.previous_button;
        self.previous_button = button;
        let trigger = ctx.channel(port, &name);
        // The button alone is enough: the channel is only required when nothing else samples.
        if trigger.is_none() && !button {
            return Err(projekt_i18n::t!("engine.channels.hold.channel_missing", channel = name));
        }
        let threshold = p.float("threshold");
        let crossed = trigger.is_some_and(|v| v >= threshold && self.previous.is_some_and(|prev| prev < threshold));
        self.previous = trigger;

        let sample = pressed || crossed;
        self.held = ctx
            .channels("input")
            .iter()
            .map(|(name, value)| {
                let kept = self.held.iter().find(|(n, _)| n == name).filter(|_| !sample);
                (name.clone(), kept.map_or(*value, |(_, v)| *v))
            })
            .collect();
        Ok(OpResult::Channels(self.held.clone()))
    }
}

operator!("channels.hold", Hold);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    fn set(e: &mut crate::Engine, g: &mut History, c: NodeId, n: NodeId, text: &str, t: f32) {
        param(g, c, "channels", ParamValue::Text(text.into()));
        e.evaluate(g.graph(), t, &[n]).unwrap();
    }

    fn setup(g: &mut History) -> (NodeId, NodeId) {
        let c = add_node(g, "channels.constant");
        param(g, c, "channels", ParamValue::Text("x = 1\ntrigger = 0".into()));
        let n = add_node(g, "channels.hold");
        link(g, c, n, "input");
        (c, n)
    }

    #[test]
    fn samples_on_rising_edges_only() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, n) = setup(&mut g);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        set(&mut e, &mut g, c, n, "x = 2\ntrigger = 0", 0.1);
        assert_eq!(channel(&e, n, "x"), 1.0);
        set(&mut e, &mut g, c, n, "x = 3\ntrigger = 1", 0.2);
        assert_eq!(channel(&e, n, "x"), 3.0);
        set(&mut e, &mut g, c, n, "x = 4\ntrigger = 1", 0.3);
        assert_eq!(channel(&e, n, "x"), 3.0);
        set(&mut e, &mut g, c, n, "x = 5\ntrigger = 0", 0.4);
        assert_eq!(channel(&e, n, "x"), 3.0);
        // Going back in time starts over.
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(channel(&e, n, "x"), 5.0);
    }

    #[test]
    fn separate_trigger_input_and_button() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, n) = setup(&mut g);
        let t = add_node(&mut g, "channels.constant");
        param(&mut g, t, "channels", ParamValue::Text("trigger = 0".into()));
        link(&mut g, t, n, "trigger");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        // The trigger of the main input is ignored.
        set(&mut e, &mut g, c, n, "x = 2\ntrigger = 1", 0.1);
        assert_eq!(channel(&e, n, "x"), 1.0);
        param(&mut g, t, "channels", ParamValue::Text("trigger = 1".into()));
        e.evaluate(g.graph(), 0.2, &[n]).unwrap();
        assert_eq!(channel(&e, n, "x"), 2.0);
        param(&mut g, c, "channels", ParamValue::Text("x = 7".into()));
        param(&mut g, n, "sample", ParamValue::Bool(true));
        e.evaluate(g.graph(), 0.3, &[n]).unwrap();
        assert_eq!(channel(&e, n, "x"), 7.0);
    }

    #[test]
    fn missing_channel_reported() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, n) = setup(&mut g);
        param(&mut g, n, "channel", ParamValue::Text("absent".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).unwrap().contains("absent"));
    }
}
