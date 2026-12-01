//! `channels.math`: operation on each channel of `a`. The operand comes from input `b` (same
//! channel name, otherwise its first channel) or, without `b`, from the `operand` parameter.

use crate::{Context, Operator, OpResult, operator};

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
        let b = ctx.channels("b");
        let output = ctx
            .channels("a")
            .iter()
            .map(|(name, x)| {
                let y = ctx.channel("b", name).or(b.first().map(|(_, v)| *v)).unwrap_or(operand);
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
}
