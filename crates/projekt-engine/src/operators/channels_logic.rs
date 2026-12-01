//! `channels.logic`: boolean operations and comparisons between a channel (input `a`) and
//! another channel (optional input `b`) or the constant `constant`.
//!
//! Boolean operations (and, or, xor, not) read a channel as true when it is at or above 0.5.
//! Comparisons (>, <, ==, between) use the values. `between` tests `b <= a <= high`, `b` being
//! the constant when input `b` is not connected. `result` is 1 or 0.
//!
//! With `hold` enabled, `held` follows `a` while `result` is 0; while `result` is 1, `held`
//! keeps the value of `a` at the moment `result` became 1.

use crate::{Context, OpResult, Operator, operator};

/// Operations, in the order of the `operation` choices of the definition.
const AND: i32 = 0;
const OR: i32 = 1;
const XOR: i32 = 2;
const NOT: i32 = 3;
const GREATER: i32 = 4;
const LESS: i32 = 5;
const EQUAL: i32 = 6;
const BETWEEN: i32 = 7;

#[derive(Default)]
struct Logic {
    holding: bool,
    frozen: f32,
}

fn truthy(v: f32) -> bool {
    v >= 0.5
}

impl Operator for Logic {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        // `hold` needs the state of the previous evaluation.
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let channel_a = p.text("channel_a");
        let a = ctx
            .channel("a", &channel_a)
            .ok_or_else(|| projekt_i18n::t!("engine.channels.logic.channel_missing", channel = channel_a))?;
        let b = if ctx.input("b").is_some() {
            let channel_b = p.text("channel_b");
            ctx.channel("b", &channel_b)
                .ok_or_else(|| projekt_i18n::t!("engine.channels.logic.channel_missing", channel = channel_b))?
        } else {
            p.float("constant")
        };

        let result = match p.int("operation") {
            AND => truthy(a) && truthy(b),
            OR => truthy(a) || truthy(b),
            XOR => truthy(a) != truthy(b),
            NOT => !truthy(a),
            GREATER => a > b,
            LESS => a < b,
            EQUAL => (a - b).abs() <= p.float("tolerance").max(0.0),
            BETWEEN => b <= a && a <= p.float("high"),
            _ => false,
        };

        let held = if p.bool("hold") {
            if result {
                if !self.holding {
                    self.holding = true;
                    self.frozen = a;
                }
                self.frozen
            } else {
                self.holding = false;
                a
            }
        } else {
            self.holding = false;
            a
        };

        Ok(OpResult::Channels(vec![
            ("result".to_string(), if result { 1.0 } else { 0.0 }),
            ("held".to_string(), held),
        ]))
    }
}

operator!("channels.logic", Logic);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use super::{AND, BETWEEN, EQUAL, GREATER, LESS, NOT, OR, XOR};
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    /// Constant `a` on the port `a` of the logic node; `b` is connected only when asked.
    fn setup(g: &mut History, operation: i32) -> (NodeId, NodeId) {
        let c = add_node(g, "channels.constant");
        param(g, c, "channels", ParamValue::Text("a = 1".into()));
        let l = add_node(g, "channels.logic");
        param(g, l, "channel_a", ParamValue::Text("a".into()));
        crate::tests::int(g, l, "operation", operation);
        link(g, c, l, "a");
        (c, l)
    }

    fn result_of(e: &mut crate::Engine, g: &mut History, l: NodeId, t: f32) -> f32 {
        e.evaluate(g.graph(), t, &[l]).unwrap();
        channel(e, l, "result")
    }

    #[test]
    fn boolean_operations_on_two_channels() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, l) = setup(&mut g, AND);
        let c2 = add_node(&mut g, "channels.constant");
        param(&mut g, c2, "channels", ParamValue::Text("b = 0".into()));
        link(&mut g, c2, l, "b");
        param(&mut g, l, "channel_b", ParamValue::Text("b".into()));
        let mut t = 0.0;
        for (op, expected) in [(AND, 0.0), (OR, 1.0), (XOR, 1.0), (NOT, 0.0)] {
            crate::tests::int(&mut g, l, "operation", op);
            assert_eq!(result_of(&mut e, &mut g, l, t), expected, "operation {op}");
            t += 0.1;
        }
        param(&mut g, c2, "channels", ParamValue::Text("b = 1".into()));
        crate::tests::int(&mut g, l, "operation", AND);
        assert_eq!(result_of(&mut e, &mut g, l, t), 1.0);
        crate::tests::int(&mut g, l, "operation", XOR);
        assert_eq!(result_of(&mut e, &mut g, l, t + 0.1), 0.0);
    }

    #[test]
    fn comparisons_with_constant() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, l) = setup(&mut g, GREATER);
        param(&mut g, l, "constant", ParamValue::Float(0.25));
        assert_eq!(result_of(&mut e, &mut g, l, 0.0), 1.0);
        crate::tests::int(&mut g, l, "operation", LESS);
        assert_eq!(result_of(&mut e, &mut g, l, 0.1), 0.0);
        crate::tests::int(&mut g, l, "operation", EQUAL);
        param(&mut g, l, "constant", ParamValue::Float(1.0005));
        param(&mut g, l, "tolerance", ParamValue::Float(0.001));
        assert_eq!(result_of(&mut e, &mut g, l, 0.2), 1.0);
        param(&mut g, l, "tolerance", ParamValue::Float(0.0001));
        assert_eq!(result_of(&mut e, &mut g, l, 0.3), 0.0);
    }

    #[test]
    fn between_uses_low_and_high() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, l) = setup(&mut g, BETWEEN);
        param(&mut g, l, "constant", ParamValue::Float(0.2));
        param(&mut g, l, "high", ParamValue::Float(0.6));
        let mut t = 0.0;
        for (x, expected) in [(0.1, 0.0), (0.2, 1.0), (0.5, 1.0), (0.7, 0.0)] {
            param(&mut g, c, "channels", ParamValue::Text(format!("a = {x}")));
            assert_eq!(result_of(&mut e, &mut g, l, t), expected, "a = {x}");
            t += 0.1;
        }
    }

    #[test]
    fn hold_freezes_the_value_while_result_is_true() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, l) = setup(&mut g, GREATER);
        param(&mut g, l, "constant", ParamValue::Float(0.5));
        param(&mut g, l, "hold", ParamValue::Bool(true));
        // a = 1 > 0.5: result 1, held = 1 (frozen when the result became true).
        e.evaluate(g.graph(), 0.0, &[l]).unwrap();
        assert_eq!(channel(&e, l, "held"), 1.0);
        param(&mut g, c, "channels", ParamValue::Text("a = 0.3".into()));
        e.evaluate(g.graph(), 0.1, &[l]).unwrap();
        assert_eq!(channel(&e, l, "result"), 0.0);
        assert!((channel(&e, l, "held") - 0.3).abs() < 1e-6);
        param(&mut g, c, "channels", ParamValue::Text("a = 0.8".into()));
        e.evaluate(g.graph(), 0.2, &[l]).unwrap();
        assert_eq!(channel(&e, l, "result"), 1.0);
        assert!((channel(&e, l, "held") - 0.8).abs() < 1e-6);
        // Still true (0.7 > 0.5): the value stays frozen at 0.8.
        param(&mut g, c, "channels", ParamValue::Text("a = 0.7".into()));
        e.evaluate(g.graph(), 0.3, &[l]).unwrap();
        assert_eq!(channel(&e, l, "result"), 1.0);
        assert!((channel(&e, l, "held") - 0.8).abs() < 1e-6);
    }

    #[test]
    fn missing_channel_reported() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, l) = setup(&mut g, AND);
        param(&mut g, l, "channel_a", ParamValue::Text("absent".into()));
        e.evaluate(g.graph(), 0.0, &[l]).unwrap();
        assert!(e.error(l).unwrap().contains("absent"));
    }
}
