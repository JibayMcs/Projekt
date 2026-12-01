//! `channels.merge`: gathers the channels of up to four inputs (`input_0`...`input_3`) into one
//! list. With `prefix`, each channel is named `in<N>_<name>` (N = 1 for `input_0`), so inputs
//! cannot collide. Without prefix, a channel name present in several inputs takes the value of
//! the last connected input that has it (its place stays the first one).

use crate::{Context, OpResult, Operator, operator};

/// Number of mergeable inputs.
const INPUTS: usize = 4;

#[derive(Default)]
struct Merge;

impl Operator for Merge {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let prefix = ctx.params.bool("prefix");
        let mut output: Vec<(String, f32)> = Vec::new();
        for k in 0..INPUTS {
            let port = format!("input_{k}");
            for (name, value) in ctx.channels(&port) {
                let key = if prefix { format!("in{}_{name}", k + 1) } else { name.clone() };
                match output.iter_mut().find(|(n, _)| *n == key) {
                    Some(slot) => slot.1 = *value,
                    None => output.push((key, *value)),
                }
            }
        }
        Ok(OpResult::Channels(output))
    }
}

operator!("channels.merge", Merge);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> Option<f32> {
        e.channels(n).iter().find(|(k, _)| k == name).map(|(_, v)| *v)
    }

    fn two_sources(g: &mut History) -> (NodeId, NodeId) {
        let a = add_node(g, "channels.constant");
        param(g, a, "channels", ParamValue::Text("x = 1; y = 3".into()));
        let b = add_node(g, "channels.constant");
        param(g, b, "channels", ParamValue::Text("x = 2".into()));
        (a, b)
    }

    #[test]
    fn prefix_keeps_both_channels() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (a, b) = two_sources(&mut g);
        let m = add_node(&mut g, "channels.merge");
        param(&mut g, m, "prefix", ParamValue::Bool(true));
        link(&mut g, a, m, "input_0");
        link(&mut g, b, m, "input_1");
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_eq!(channel(&e, m, "in1_x"), Some(1.0));
        assert_eq!(channel(&e, m, "in1_y"), Some(3.0));
        assert_eq!(channel(&e, m, "in2_x"), Some(2.0));
        assert_eq!(channel(&e, m, "x"), None);
    }

    #[test]
    fn without_prefix_the_last_input_wins() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (a, b) = two_sources(&mut g);
        let m = add_node(&mut g, "channels.merge");
        link(&mut g, a, m, "input_0");
        link(&mut g, b, m, "input_2");
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_eq!(channel(&e, m, "x"), Some(2.0));
        assert_eq!(channel(&e, m, "y"), Some(3.0));
        assert_eq!(e.channels(m).len(), 2);
    }
}
