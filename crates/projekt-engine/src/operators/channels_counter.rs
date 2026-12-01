//! `channels.counter`: counts the rising crossings of `threshold` on a channel.
//!
//! The count goes back to zero on a rising edge of the `reset_button` parameter (a button), or
//! on a rising crossing of `reset_threshold` by the channel `reset_channel` of the optional
//! `reset` input. A reset takes precedence over counting during the same evaluation.
//! `count` is the total; `count_mod` is the total modulo `modulo` (the total itself when
//! `modulo` is below 1).

use crate::{Context, OpResult, Operator, operator};

#[derive(Default)]
struct Counter {
    count: u64,
    previous: Option<f32>,
    previous_reset: Option<f32>,
    previous_button: bool,
}

impl Operator for Counter {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        // Edge detection on every evaluation: the button and the channels must be sampled each frame.
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let channel = p.text("channel");
        let value = ctx
            .channel("input", &channel)
            .ok_or_else(|| projekt_i18n::t!("engine.channels.counter.channel_missing", channel = channel))?;
        let threshold = p.float("threshold");

        let button = p.bool("reset_button");
        let mut reset = button && !self.previous_button;
        self.previous_button = button;

        if ctx.input("reset").is_some() {
            let reset_channel = p.text("reset_channel");
            let reset_value = ctx
                .channel("reset", &reset_channel)
                .ok_or_else(|| projekt_i18n::t!("engine.channels.counter.reset_channel_missing", channel = reset_channel))?;
            let reset_threshold = p.float("reset_threshold");
            reset |= self.previous_reset.is_some_and(|prev| prev < reset_threshold) && reset_value >= reset_threshold;
            self.previous_reset = Some(reset_value);
        }

        if reset {
            self.count = 0;
        } else if self.previous.is_some_and(|prev| prev < threshold) && value >= threshold {
            self.count += 1;
        }
        self.previous = Some(value);

        let modulo = p.int("modulo");
        let count_mod = if modulo >= 1 { (self.count % modulo as u64) as f32 } else { self.count as f32 };
        Ok(OpResult::Channels(vec![
            ("count".to_string(), self.count as f32),
            ("count_mod".to_string(), count_mod),
        ]))
    }
}

operator!("channels.counter", Counter);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    /// Constant `x` (the counted channel) linked to the counter, threshold 0.5.
    fn setup(g: &mut History) -> (NodeId, NodeId) {
        let c = add_node(g, "channels.constant");
        param(g, c, "channels", ParamValue::Text("x = 0".into()));
        let k = add_node(g, "channels.counter");
        param(g, k, "channel", ParamValue::Text("x".into()));
        param(g, k, "threshold", ParamValue::Float(0.5));
        link(g, c, k, "input");
        (c, k)
    }

    fn set_x(e: &mut crate::Engine, g: &mut History, c: NodeId, k: NodeId, x: f32, t: f32) {
        param(g, c, "channels", ParamValue::Text(format!("x = {x}")));
        e.evaluate(g.graph(), t, &[k]).unwrap();
    }

    #[test]
    fn counts_rising_crossings_only() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, k) = setup(&mut g);
        set_x(&mut e, &mut g, c, k, 0.0, 0.0);
        set_x(&mut e, &mut g, c, k, 1.0, 1.0);
        assert_eq!(channel(&e, k, "count"), 1.0);
        // Staying above the threshold is not a new edge.
        set_x(&mut e, &mut g, c, k, 0.9, 1.4);
        assert_eq!(channel(&e, k, "count"), 1.0);
        set_x(&mut e, &mut g, c, k, 0.2, 2.1);
        set_x(&mut e, &mut g, c, k, 0.8, 3.3);
        set_x(&mut e, &mut g, c, k, 0.0, 3.4);
        set_x(&mut e, &mut g, c, k, 0.6, 4.0);
        assert_eq!(channel(&e, k, "count"), 3.0);
    }

    #[test]
    fn modulo_output() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, k) = setup(&mut g);
        param(&mut g, k, "modulo", ParamValue::Int(2));
        let mut t = 0.0;
        for _ in 0..3 {
            set_x(&mut e, &mut g, c, k, 0.0, t);
            set_x(&mut e, &mut g, c, k, 1.0, t + 0.25);
            t += 0.5;
        }
        assert_eq!(channel(&e, k, "count"), 3.0);
        assert_eq!(channel(&e, k, "count_mod"), 1.0);
    }

    #[test]
    fn reset_button_and_reset_channel() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, k) = setup(&mut g);
        let r = add_node(&mut g, "channels.constant");
        param(&mut g, r, "channels", ParamValue::Text("r = 0".into()));
        link(&mut g, r, k, "reset");
        param(&mut g, k, "reset_channel", ParamValue::Text("r".into()));
        set_x(&mut e, &mut g, c, k, 0.0, 0.0);
        set_x(&mut e, &mut g, c, k, 1.0, 1.0);
        set_x(&mut e, &mut g, c, k, 0.0, 2.0);
        set_x(&mut e, &mut g, c, k, 1.0, 3.0);
        assert_eq!(channel(&e, k, "count"), 2.0);
        // Button: rising edge resets, holding it does not reset again.
        param(&mut g, k, "reset_button", ParamValue::Bool(true));
        e.evaluate(g.graph(), 3.5, &[k]).unwrap();
        assert_eq!(channel(&e, k, "count"), 0.0);
        set_x(&mut e, &mut g, c, k, 0.0, 4.0);
        set_x(&mut e, &mut g, c, k, 1.0, 4.5);
        assert_eq!(channel(&e, k, "count"), 1.0);
        param(&mut g, k, "reset_button", ParamValue::Bool(false));
        // Reset channel crossing 0.5 upwards.
        param(&mut g, r, "channels", ParamValue::Text("r = 1".into()));
        set_x(&mut e, &mut g, c, k, 0.0, 5.0);
        assert_eq!(channel(&e, k, "count"), 0.0);
    }

    #[test]
    fn missing_channel_reported() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, k) = setup(&mut g);
        param(&mut g, k, "channel", ParamValue::Text("absent".into()));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        assert!(e.error(k).unwrap().contains("absent"));
    }
}
