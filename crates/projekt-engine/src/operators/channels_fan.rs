//! `channels.fan`: in `fan out` mode, the integer `index` becomes `count` channels named
//! `<prefix>0`...: the one at `index` is 1, the others 0 (an index out of range, -1 included,
//! gives all zeros). In `fan in` mode, it is the reverse: the first channel with the highest value
//! among `<prefix>0`...`<prefix>N-1` (above 0.5) gives the output `index`, or -1 when none is.

use crate::{Context, OpResult, Operator, operator};

/// Channel value above which a fan-in channel counts as active.
const ACTIVE: f32 = 0.5;

#[derive(Default)]
struct Fan;

impl Operator for Fan {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let count = ctx.params.int("count").clamp(1, 64) as usize;
        let prefix = ctx.params.text("prefix");
        if ctx.params.int("mode") == 1 {
            let mut best: Option<(usize, f32)> = None;
            for k in 0..count {
                let value = ctx.channel("input", &format!("{prefix}{k}")).unwrap_or(0.0);
                if best.is_none_or(|(_, b)| value > b) {
                    best = Some((k, value));
                }
            }
            let index = match best {
                Some((k, value)) if value > ACTIVE => k as f32,
                _ => -1.0,
            };
            return Ok(OpResult::Channels(vec![("index".into(), index)]));
        }
        let index = ctx.params.float("index").round() as i64;
        let output = (0..count)
            .map(|k| (format!("{prefix}{k}"), if k as i64 == index { 1.0 } else { 0.0 }))
            .collect();
        Ok(OpResult::Channels(output))
    }
}

operator!("channels.fan", Fan);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    #[test]
    fn fan_out_lights_one_channel() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let f = add_node(&mut g, "channels.fan");
        param(&mut g, f, "count", ParamValue::Int(4));
        param(&mut g, f, "index", ParamValue::Float(2.0));
        e.evaluate(g.graph(), 0.0, &[f]).unwrap();
        let values: Vec<f32> = (0..4).map(|k| channel(&e, f, &format!("fan{k}"))).collect();
        assert_eq!(values, vec![0.0, 0.0, 1.0, 0.0]);
        param(&mut g, f, "index", ParamValue::Float(-1.0));
        e.evaluate(g.graph(), 1.0, &[f]).unwrap();
        assert!((0..4).all(|k| channel(&e, f, &format!("fan{k}")) == 0.0));
    }

    #[test]
    fn fan_in_reads_the_active_channel() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("fan0 = 0; fan1 = 0; fan2 = 1; fan3 = 0".into()));
        let f = add_node(&mut g, "channels.fan");
        param(&mut g, f, "mode", ParamValue::Int(1));
        param(&mut g, f, "count", ParamValue::Int(4));
        link(&mut g, c, f, "input");
        e.evaluate(g.graph(), 0.0, &[f]).unwrap();
        assert_eq!(channel(&e, f, "index"), 2.0);
        param(&mut g, c, "channels", ParamValue::Text("fan0 = 0; fan1 = 0; fan2 = 0; fan3 = 0".into()));
        e.evaluate(g.graph(), 1.0, &[f]).unwrap();
        assert_eq!(channel(&e, f, "index"), -1.0);
    }

    #[test]
    fn fan_in_takes_the_first_of_equal_values() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("fan0 = 0; fan1 = 1; fan2 = 1; fan3 = 0".into()));
        let f = add_node(&mut g, "channels.fan");
        param(&mut g, f, "mode", ParamValue::Int(1));
        link(&mut g, c, f, "input");
        e.evaluate(g.graph(), 0.0, &[f]).unwrap();
        assert_eq!(channel(&e, f, "index"), 1.0);
    }
}
