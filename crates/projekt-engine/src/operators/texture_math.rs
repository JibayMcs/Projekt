//! `texture.math`: per-pixel operation on the colour channels of `a` (alpha is kept): add,
//! multiply, power, absolute value, clamp, gamma, fract, step and smoothstep. The second
//! operand is `b` when it is connected, the constant `value` otherwise.

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Math;

impl Fullscreen for Math {
    const INPUTS: &'static [&'static str] = &["a", "b"];
    // u.p = (operation, constant, low, high); u.q.x = 1 when `b` is connected.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let x = textureSampleLevel(a, smp, in.uv, 0.0);
    let other = textureSampleLevel(b, smp, in.uv, 0.0).rgb;
    let y = select(vec3<f32>(u.p.y), other, u.q.x > 0.5);
    let op = i32(round(u.p.x));
    var r = x.rgb;
    if (op == 0) {
        r = x.rgb + y;
    } else if (op == 1) {
        r = x.rgb * y;
    } else if (op == 2) {
        r = pow(max(x.rgb, vec3<f32>(0.0)), y);
    } else if (op == 3) {
        r = abs(x.rgb);
    } else if (op == 4) {
        r = clamp(x.rgb, vec3<f32>(u.p.z), vec3<f32>(u.p.w));
    } else if (op == 5) {
        r = pow(max(x.rgb, vec3<f32>(0.0)), vec3<f32>(1.0) / max(y, vec3<f32>(0.0001)));
    } else if (op == 6) {
        r = fract(x.rgb);
    } else if (op == 7) {
        r = step(y, x.rgb);
    } else {
        r = smoothstep(vec3<f32>(u.p.z), vec3<f32>(u.p.w), x.rgb);
    }
    return vec4<f32>(r, x.a);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms {
            p: [p.int("operation") as f32, p.float("value"), p.float("low"), p.float("high")],
            q: [if ctx.texture("b").is_some() { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            ..Default::default()
        }
    }
}

fullscreen!("texture.math", Math);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn gray(g: &mut History, v: f32) -> NodeId {
        let c = add_node(g, "texture.color");
        param(g, c, "color", ParamValue::Color([v, v, v, 1.0]));
        c
    }

    fn math(g: &mut History, operation: i32) -> NodeId {
        let a = gray(g, 0.5);
        let n = add_node(g, "texture.math");
        link(g, a, n, "a");
        param(g, n, "operation", ParamValue::Int(operation));
        n
    }

    #[test]
    fn add_with_the_constant_when_b_is_not_connected() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = math(&mut g, 0);
        param(&mut g, n, "value", ParamValue::Float(0.25));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_none(), "{:?}", e.error(n));
        assert!(approx_eq(e.read_rgba8(n).unwrap().get_pixel(3, 3).0[0], 191));
    }

    #[test]
    fn multiply_with_the_connected_input_b() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = math(&mut g, 1);
        let b = gray(&mut g, 0.5);
        link(&mut g, b, n, "b");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(approx_eq(e.read_rgba8(n).unwrap().get_pixel(3, 3).0[0], 64));
    }

    #[test]
    fn step_and_fract() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let step = math(&mut g, 7);
        param(&mut g, step, "value", ParamValue::Float(0.25));
        let fract = math(&mut g, 6);
        e.evaluate(g.graph(), 0.0, &[step, fract]).unwrap();
        assert_eq!(e.read_rgba8(step).unwrap().get_pixel(3, 3).0[0], 255, "0.5 >= 0.25");
        assert!(approx_eq(e.read_rgba8(fract).unwrap().get_pixel(3, 3).0[0], 128), "fract(0.5)");
    }

    #[test]
    fn an_unconnected_a_is_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.math");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
