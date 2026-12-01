//! `texture.shape`: circle, rectangle, regular polygon, star or ring, drawn from a signed
//! distance in the fragment shader (fullscreen operator, no input).

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Shape;

impl Fullscreen for Shape {
    // u.p = (shape, sides, rotation in radians, corner radius)
    // u.q = (center x, center y in uv, half width, half height in image heights)
    // u.r = fill color (alpha 0 when the fill is off); u.s = outline color
    // u.t = (outline width, softness, star sharpness or ring width, outline on)
    const FRAGMENT: &'static str = r#"
const PI: f32 = 3.141592653;

fn pmod(x: f32, y: f32) -> f32 { return x - y * floor(x / y); }

// Regular polygon and star share the same angular folding (apex up).
fn fold(p: vec2<f32>, an: f32) -> vec2<f32> {
    let bn = pmod(atan2(p.x, p.y), 2.0 * an) - an;
    return length(p) * vec2<f32>(cos(bn), abs(sin(bn)));
}

fn shape_distance(p: vec2<f32>) -> f32 {
    let h = u.q.zw;
    let m = min(h.x, h.y);
    let kind = i32(round(u.p.x));
    let n = max(u.p.y, 3.0);
    if (kind == 1) {
        let rr = clamp(u.p.w, 0.0, 1.0) * m;
        let q = abs(p) - h + vec2<f32>(rr);
        return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - rr;
    }
    if (kind == 2) {
        let an = PI / n;
        let acs = vec2<f32>(cos(an), sin(an));
        var q = fold(p, an) - m * acs;
        q.y += clamp(-q.y, 0.0, m * acs.y);
        return length(q) * sign(q.x);
    }
    if (kind == 3) {
        let an = PI / n;
        let en = PI / mix(n, 2.0, clamp(u.t.z, 0.0, 1.0));
        let acs = vec2<f32>(cos(an), sin(an));
        let ecs = vec2<f32>(cos(en), sin(en));
        var q = fold(p, an) - m * acs;
        q += ecs * clamp(-dot(q, ecs), 0.0, m * acs.y / ecs.y);
        return length(q) * sign(q.x);
    }
    if (kind == 4) {
        let w = clamp(u.t.z, 0.0, 1.0) * m;
        return abs(length(p) - (m - 0.5 * w)) - 0.5 * w;
    }
    // Circle (an ellipse when the two sizes differ).
    return (length(p / max(h, vec2<f32>(1e-6))) - 1.0) * m;
}

fn cover(d: f32, e: f32) -> f32 {
    return clamp(0.5 - d / e, 0.0, 1.0);
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let aspect = u.globals.y / u.globals.z;
    var p = vec2<f32>((in.uv.x - u.q.x) * aspect, u.q.y - in.uv.y);
    let c = cos(u.p.z);
    let s = sin(u.p.z);
    p = vec2<f32>(c * p.x + s * p.y, -s * p.x + c * p.y);
    let d = shape_distance(p);
    let e = max(u.t.y, 1.0 / u.globals.z);
    let w = 0.5 * u.t.x * u.t.w;
    let outer = cover(d - w, e);
    let inner = cover(d + w, e);
    let a_fill = inner * u.r.a;
    let a_line = (outer - inner) * u.s.a;
    let a = a_fill + a_line;
    if (a <= 0.0) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>((u.r.rgb * a_fill + u.s.rgb * a_line) / a, a);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        let kind = p.int("shape");
        let c = p.vec2("position");
        let size = p.vec2("size");
        let mut fill = p.color("fill_color");
        if !p.bool("fill") {
            fill[3] = 0.0;
        }
        let outline = p.float("outline_width");
        let extra = match kind {
            3 => p.float("sharpness"),
            4 => p.float("ring_width"),
            _ => 0.0,
        };
        Uniforms {
            p: [kind as f32, p.int("sides") as f32, p.float("rotation").to_radians(), p.float("corner_radius")],
            q: [c[0], c[1], size[0] * 0.5, size[1] * 0.5],
            r: fill,
            s: p.color("outline_color"),
            t: [outline, p.float("softness"), extra, if outline > 0.0 { 1.0 } else { 0.0 }],
            ..Default::default()
        }
    }
}

fullscreen!("texture.shape", Shape);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn alpha_at(e: &mut crate::Engine, g: &History, n: projekt_graph::NodeId, x: u32, y: u32) -> u8 {
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        e.read_rgba8(n).unwrap().get_pixel(x, y).0[3]
    }

    #[test]
    fn circle_is_at_its_position() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.shape");
        param(&mut g, n, "position", ParamValue::Vec2([0.25, 0.5]));
        param(&mut g, n, "size", ParamValue::Vec2([0.5, 0.5]));
        assert_eq!(alpha_at(&mut e, &g, n, 16, 18), 255);
        assert_eq!(alpha_at(&mut e, &g, n, 48, 18), 0);
        assert_eq!(alpha_at(&mut e, &g, n, 16, 1), 0);
    }

    #[test]
    fn rounded_rectangle_cuts_its_corners() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.shape");
        param(&mut g, n, "shape", ParamValue::Int(1));
        param(&mut g, n, "size", ParamValue::Vec2([1.0, 0.8]));
        param(&mut g, n, "corner_radius", ParamValue::Float(1.0));
        // The size is in image heights: 0.8 high, 1.0 wide, centered.
        assert_eq!(alpha_at(&mut e, &g, n, 32, 18), 255);
        assert_eq!(alpha_at(&mut e, &g, n, 32, 17), 255);
        assert_eq!(alpha_at(&mut e, &g, n, 15, 6), 0);
        param(&mut g, n, "corner_radius", ParamValue::Float(0.0));
        assert_eq!(alpha_at(&mut e, &g, n, 15, 6), 255);
    }

    #[test]
    fn ring_is_hollow_and_outline_is_drawn() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.shape");
        param(&mut g, n, "shape", ParamValue::Int(4));
        param(&mut g, n, "size", ParamValue::Vec2([0.9, 0.9]));
        param(&mut g, n, "ring_width", ParamValue::Float(0.3));
        assert_eq!(alpha_at(&mut e, &g, n, 32, 18), 0);
        assert_eq!(alpha_at(&mut e, &g, n, 32, 3), 255);
        // Outline only: the center of a filled circle is empty when the fill is off.
        param(&mut g, n, "shape", ParamValue::Int(0));
        param(&mut g, n, "fill", ParamValue::Bool(false));
        param(&mut g, n, "outline_width", ParamValue::Float(0.1));
        assert_eq!(alpha_at(&mut e, &g, n, 32, 18), 0);
        assert_eq!(alpha_at(&mut e, &g, n, 32, 2), 255);
    }

    #[test]
    fn polygon_and_star_are_filled_in_the_middle_only() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.shape");
        param(&mut g, n, "size", ParamValue::Vec2([0.9, 0.9]));
        for (kind, sides) in [(2, 6), (3, 5)] {
            param(&mut g, n, "shape", ParamValue::Int(kind));
            param(&mut g, n, "sides", ParamValue::Int(sides));
            assert_eq!(alpha_at(&mut e, &g, n, 32, 18), 255, "kind {kind}");
            assert_eq!(alpha_at(&mut e, &g, n, 1, 1), 0, "kind {kind}");
            assert_eq!(alpha_at(&mut e, &g, n, 62, 34), 0, "kind {kind}");
        }
    }
}
