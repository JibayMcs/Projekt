//! `channels.math`: operation on each channel of `a`. The operand comes from input `b`, paired
//! with the channel of `a` by the `association` parameter, or, without `b`, from the `operand`
//! parameter.

use crate::{Context, Operator, OpResult, operator};

/// Values of `association` (0, by name, is the default): how each channel of `a` finds its
/// operand in `b`.
const BY_POSITION: i32 = 1;
const ONE_CHANNEL: i32 = 2;

#[derive(Default)]
struct Math;

/// Computes `x op y`. `range` = (input min, input max, output min, output max) for the
/// "Range" operation. Division by zero and non-finite results give 0.
fn compute(op: i32, x: f32, y: f32, range: [f32; 4]) -> f32 {
    let r = match op {
        0 => x + y,
        1 => x - y,
        2 => x * y,
        3 => {
            if y == 0.0 {
                0.0
            } else {
                x / y
            }
        }
        4 => x.min(y),
        5 => x.max(y),
        6 => {
            let [in_min, in_max, out_min, out_max] = range;
            if in_max == in_min { out_min } else { out_min + (x - in_min) / (in_max - in_min) * (out_max - out_min) }
        }
        7 => x.powf(y),
        8 => x.abs(),
        _ => x,
    };
    if r.is_finite() { r } else { 0.0 }
}

impl Operator for Math {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let (op, operand) = (p.int("operation"), p.float("operand"));
        let range = [p.float("input_min"), p.float("input_max"), p.float("output_min"), p.float("output_max")];
        let association = p.int("association");
        let wanted = p.text("b_channel");
        let b = ctx.channels("b");
        // Fallback when `b` has no matching channel: its first channel, then the operand.
        let first_b = b.first().map(|(_, v)| *v);
        let output = ctx
            .channels("a")
            .iter()
            .enumerate()
            .map(|(i, (name, x))| {
                let paired = match association {
                    BY_POSITION => b.get(i).map(|(_, v)| *v),
                    ONE_CHANNEL if wanted.is_empty() => None,
                    ONE_CHANNEL => ctx.channel("b", &wanted),
                    _ => ctx.channel("b", name),
                };
                let y = paired.or(first_b).unwrap_or(operand);
                (name.clone(), compute(op, *x, y, range))
            })
            .collect();
        Ok(OpResult::Channels(output))
    }
}

operator!("channels.math", Math);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn assert_approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap_or_else(|| panic!("channel {name} missing")).1
    }

    /// Constant `x = 2; y = -3` linked to `a` of a new math node. Returns the math node.
    fn chain(g: &mut History, operation: i32, operand: f32) -> NodeId {
        let c = add_node(g, "channels.constant");
        param(g, c, "channels", ParamValue::Text("x = 2; y = -3".into()));
        let m = add_node(g, "channels.math");
        crate::tests::int(g, m, "operation", operation);
        param(g, m, "operand", ParamValue::Float(operand));
        link(g, c, m, "a");
        m
    }

    #[test]
    fn addition_multiplication_with_operand() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let m = chain(&mut g, 0, 3.0);
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "x"), 5.0);
        assert_approx_eq(channel(&e, m, "y"), 0.0);
        param(&mut g, m, "operation", ParamValue::Int(2));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "x"), 6.0);
        assert_approx_eq(channel(&e, m, "y"), -9.0);
    }

    #[test]
    fn subtraction_division_and_division_by_zero() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let m = chain(&mut g, 1, 4.0);
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "x"), -2.0);
        param(&mut g, m, "operation", ParamValue::Int(3));
        param(&mut g, m, "operand", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "x"), 0.0);
        param(&mut g, m, "operand", ParamValue::Float(-2.0));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "x"), -1.0);
    }

    #[test]
    fn minimum_maximum_power_absolute_value() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let m = chain(&mut g, 4, 1.0);
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "x"), 1.0);
        assert_approx_eq(channel(&e, m, "y"), -3.0);
        param(&mut g, m, "operation", ParamValue::Int(5));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "y"), 1.0);
        param(&mut g, m, "operation", ParamValue::Int(7));
        param(&mut g, m, "operand", ParamValue::Float(3.0));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "x"), 8.0);
        param(&mut g, m, "operation", ParamValue::Int(8));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "y"), 3.0);
    }

    #[test]
    fn input_range_to_output_range() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 5; y = 10".into()));
        let m = add_node(&mut g, "channels.math");
        crate::tests::int(&mut g, m, "operation", 6);
        param(&mut g, m, "input_min", ParamValue::Float(0.0));
        param(&mut g, m, "input_max", ParamValue::Float(10.0));
        param(&mut g, m, "output_min", ParamValue::Float(-1.0));
        param(&mut g, m, "output_max", ParamValue::Float(1.0));
        link(&mut g, c, m, "a");
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "x"), 0.0);
        assert_approx_eq(channel(&e, m, "y"), 1.0);
    }

    #[test]
    fn two_inputs_paired_by_name() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let a = add_node(&mut g, "channels.constant");
        param(&mut g, a, "channels", ParamValue::Text("x = 2; y = -3".into()));
        let b = add_node(&mut g, "channels.constant");
        param(&mut g, b, "channels", ParamValue::Text("y = 10; x = 1".into()));
        let m = add_node(&mut g, "channels.math");
        link(&mut g, a, m, "a");
        link(&mut g, b, m, "b");
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "x"), 3.0);
        assert_approx_eq(channel(&e, m, "y"), 7.0);
    }

    /// Math node with constant `a` = `a_channels` and constant `b` = `b_channels` linked to it.
    fn pair(g: &mut History, a_channels: &str, b_channels: &str) -> NodeId {
        let a = add_node(g, "channels.constant");
        param(g, a, "channels", ParamValue::Text(a_channels.into()));
        let b = add_node(g, "channels.constant");
        param(g, b, "channels", ParamValue::Text(b_channels.into()));
        let m = add_node(g, "channels.math");
        link(g, a, m, "a");
        link(g, b, m, "b");
        m
    }

    #[test]
    fn association_by_position_pairs_the_i_th_channels() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let m = pair(&mut g, "x = 2; y = -3", "y = 10; x = 1");
        crate::tests::int(&mut g, m, "operation", 0);
        crate::tests::int(&mut g, m, "association", 1);
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        // Output names stay those of `a`: x pairs with 10 (first of b), y with 1.
        assert_approx_eq(channel(&e, m, "x"), 12.0);
        assert_approx_eq(channel(&e, m, "y"), -2.0);
        assert_eq!(e.channels(m).len(), 2);
    }

    #[test]
    fn association_by_position_falls_back_to_first_channel_of_b() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let m = pair(&mut g, "x = 2; y = -3; z = 4", "level = 10");
        crate::tests::int(&mut g, m, "operation", 2);
        crate::tests::int(&mut g, m, "association", 1);
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "x"), 20.0);
        assert_approx_eq(channel(&e, m, "y"), -30.0);
        assert_approx_eq(channel(&e, m, "z"), 40.0);
    }

    #[test]
    fn association_one_channel_multiplies_every_channel_by_that_channel() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        // Keys `value` times level `level`: the product is the expected output.
        let m = pair(&mut g, "value = 0.25; other = 2", "level = 0.5; value = 10");
        crate::tests::int(&mut g, m, "operation", 2);
        crate::tests::int(&mut g, m, "association", 2);
        param(&mut g, m, "b_channel", ParamValue::Text("level".into()));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "value"), 0.125);
        assert_approx_eq(channel(&e, m, "other"), 1.0);
        assert_eq!(e.channels(m).len(), 2);
    }

    #[test]
    fn association_one_channel_empty_or_missing_name_uses_first_channel_of_b() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let m = pair(&mut g, "value = 0.25", "level = 0.5; other = 7");
        crate::tests::int(&mut g, m, "operation", 2);
        crate::tests::int(&mut g, m, "association", 2);
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "value"), 0.125);
        param(&mut g, m, "b_channel", ParamValue::Text("absent".into()));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "value"), 0.125);
    }

    #[test]
    fn association_default_is_by_name() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let m = pair(&mut g, "value = 0.25", "level = 0.5; value = 10");
        crate::tests::int(&mut g, m, "operation", 2);
        // b_channel is ignored in the default mode: `value` pairs with `value`.
        param(&mut g, m, "b_channel", ParamValue::Text("level".into()));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_approx_eq(channel(&e, m, "value"), 2.5);
    }
}
