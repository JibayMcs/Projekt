//! `channels.switch`: outputs one of four channel inputs (`input_0`...`input_3`), chosen by the
//! rounded `index` parameter (bindable). With a `fade` time, the output blends from the previous
//! output to the new source over that time (linear, driven by the elapsed time); a channel the
//! new source does not have goes to the blend of the previous one.

use crate::{Context, OpResult, Operator, Params, operator};

/// Number of selectable inputs.
const INPUTS: usize = 4;

#[derive(Default)]
struct Switch {
    /// Index selected by the last evaluation (`None` before the first one).
    index: Option<usize>,
    /// Blend progress from `last` (0) to the selected source (1).
    mix: f32,
    /// Output of the previous evaluation.
    last: Vec<(String, f32)>,
    /// Output at the moment the index changed: the fixed starting point of the fade.
    from: Vec<(String, f32)>,
}

/// Linear blend of two channel lists; channels of `to` define the result (missing ones in `from`
/// start at their own target).
fn blend(from: &[(String, f32)], to: &[(String, f32)], mix: f32) -> Vec<(String, f32)> {
    to.iter()
        .map(|(name, target)| {
            let start = from.iter().find(|(n, _)| n == name).map_or(*target, |(_, v)| *v);
            (name.clone(), start + (target - start) * mix)
        })
        .collect()
}

impl Operator for Switch {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let index = (ctx.params.float("index").round().max(0.0) as usize).min(INPUTS - 1);
        let fade = ctx.params.float("fade").max(0.0);
        match self.index {
            None => {
                self.index = Some(index);
                self.mix = 1.0;
            }
            Some(previous) if previous != index => {
                self.index = Some(index);
                self.mix = 0.0;
                self.from = self.last.clone();
            }
            _ => {}
        }
        if self.mix < 1.0 {
            self.mix = if fade <= 0.0 { 1.0 } else { (self.mix + ctx.dt / fade).min(1.0) };
        }
        let port = format!("input_{index}");
        let output = blend(&self.from, ctx.channels(&port), self.mix);
        self.last = output.clone();
        Ok(OpResult::Channels(output))
    }
}

operator!("channels.switch", Switch);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn chooses_the_indexed_input_without_fade() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let a = add_node(&mut g, "channels.constant");
        param(&mut g, a, "channels", ParamValue::Text("x = 0.1".into()));
        let b = add_node(&mut g, "channels.constant");
        param(&mut g, b, "channels", ParamValue::Text("x = 0.2".into()));
        let s = add_node(&mut g, "channels.switch");
        link(&mut g, a, s, "input_0");
        link(&mut g, b, s, "input_1");
        param(&mut g, s, "index", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert!((channel(&e, s, "x") - 0.1).abs() < 1e-6);
        param(&mut g, s, "index", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 1.0, &[s]).unwrap();
        assert!((channel(&e, s, "x") - 0.2).abs() < 1e-6);
        // Index 3 (input_3, unlinked): the node has no channel.
        param(&mut g, s, "index", ParamValue::Float(3.0));
        e.evaluate(g.graph(), 2.0, &[s]).unwrap();
        assert!(e.channels(s).is_empty());
    }

    #[test]
    fn crossfade_over_the_fade_time() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let a = add_node(&mut g, "channels.constant");
        param(&mut g, a, "channels", ParamValue::Text("x = 0".into()));
        let b = add_node(&mut g, "channels.constant");
        param(&mut g, b, "channels", ParamValue::Text("x = 1".into()));
        let s = add_node(&mut g, "channels.switch");
        link(&mut g, a, s, "input_0");
        link(&mut g, b, s, "input_1");
        param(&mut g, s, "fade", ParamValue::Float(2.0));
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert!(channel(&e, s, "x").abs() < 1e-6);
        param(&mut g, s, "index", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.5, &[s]).unwrap();
        assert!((channel(&e, s, "x") - 0.25).abs() < 1e-3, "{}", channel(&e, s, "x"));
        e.evaluate(g.graph(), 1.0, &[s]).unwrap();
        assert!((channel(&e, s, "x") - 0.5).abs() < 1e-3, "{}", channel(&e, s, "x"));
        e.evaluate(g.graph(), 2.5, &[s]).unwrap();
        assert!((channel(&e, s, "x") - 1.0).abs() < 1e-6);
    }
}
