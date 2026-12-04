//! `texture.crt`: CRT TV or monitor emulation in a single fullscreen pass. The tube is curved
//! (barrel distortion, rounded black corners), the signal is blurred horizontally and its red
//! and blue guns may miss convergence, bright areas bleed (halation, multi-tap blur), then
//! come the scanlines, the phosphor mask, the tint of the style, the hum bar, the vignette and
//! the grain. Pixel sizes are output pixels. Animated effects follow the time at the field
//! rate [`FIELD_RATE`], whatever the display rate.

use crate::{Context, Fullscreen, Params, Uniforms, fullscreen};

/// Fields per second of the emulated signal: grain, flicker and interlacing change at this rate.
const FIELD_RATE: f32 = 60.0;

/// Look of a `style` choice: mask used when `mask` is "from the style" (shader numbering:
/// 0 none, 1 aperture grille, 2 shadow mask, 3 slot mask), phosphor tint and color saturation
/// (0 for a monochrome tube).
struct Style {
    mask: i32,
    tint: [f32; 3],
    saturation: f32,
}

fn style(index: i32) -> Style {
    let (mask, tint, saturation) = match index {
        1 => (1, [1.0, 1.0, 1.0], 1.0),     // PVM monitor
        2 => (2, [1.0, 0.98, 1.06], 1.25),  // arcade cabinet
        3 => (0, [0.25, 1.0, 0.35], 0.0),   // green monochrome
        4 => (0, [1.0, 0.69, 0.14], 0.0),   // amber monochrome
        _ => (3, [1.04, 1.0, 0.94], 1.1),   // consumer TV
    };
    Style { mask, tint, saturation }
}

/// Number of the current field since time 0 (rounded: a time of `n / FIELD_RATE` is field `n`).
fn field(time: f32) -> u32 {
    (time.max(0.0) * FIELD_RATE + 0.5) as u32
}

/// Brightness multiplier of the flicker: a random dip per field.
fn flicker_gain(strength: f32, field: u32) -> f32 {
    let mut h = field.wrapping_mul(0x9E37_79B9) ^ 0x5bd1_e995;
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 13;
    let random = (h >> 8) as f32 / (1u32 << 24) as f32;
    1.0 - strength.clamp(0.0, 1.0) * 0.35 * random
}

struct Crt;

impl Fullscreen for Crt {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (curvature, corner radius, scanline strength, line count or 0 to follow the output)
    // u.q = (mask type, mask strength, mask size in px, glow)
    // u.r = (softness in px, convergence in px, vignette, noise)
    // u.s = (hum bar position, hum bar strength, saturation, interlace 0 or 1)
    // u.t = (tint * brightness * flicker, contrast)
    const FRAGMENT: &'static str = r#"
// Same value as the Rust constant FIELD_RATE (checked by a test).
const FIELD_RATE: f32 = 60.0;
const TAU: f32 = 6.2831853;
const LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);

fn warp(uv: vec2<f32>) -> vec2<f32> {
    let c = uv * 2.0 - 1.0;
    let bend = vec2<f32>(c.y * c.y, c.x * c.x) * u.p.x * 0.25;
    return c * (1.0 + bend) * 0.5 + 0.5;
}

// Horizontal low-pass of the signal (limited bandwidth).
fn signal(uv: vec2<f32>) -> vec3<f32> {
    if (u.r.x <= 0.0) {
        return textureSampleLevel(input, smp, uv, 0.0).rgb;
    }
    let step = vec2<f32>(u.r.x * 0.5 / u.globals.y, 0.0);
    var c = textureSampleLevel(input, smp, uv, 0.0).rgb * 6.0;
    c += textureSampleLevel(input, smp, uv - step, 0.0).rgb * 4.0;
    c += textureSampleLevel(input, smp, uv + step, 0.0).rgb * 4.0;
    c += textureSampleLevel(input, smp, uv - step * 2.0, 0.0).rgb;
    c += textureSampleLevel(input, smp, uv + step * 2.0, 0.0).rgb;
    return c / 16.0;
}

// Halation: two rings of taps, sized relative to the image height.
fn halo(uv: vec2<f32>) -> vec3<f32> {
    let unit = vec2<f32>(u.globals.z / u.globals.y, 1.0);
    var c = vec3<f32>(0.0);
    for (var i = 0; i < 8; i++) {
        let a = f32(i) * TAU / 8.0;
        let near = vec2<f32>(cos(a), sin(a)) * unit * 0.007;
        let far = vec2<f32>(cos(a + TAU / 16.0), sin(a + TAU / 16.0)) * unit * 0.018;
        c += textureSampleLevel(input, smp, uv + near, 0.0).rgb * 2.0;
        c += textureSampleLevel(input, smp, uv + far, 0.0).rgb;
    }
    return c / 24.0;
}

fn phosphor_mask(pos: vec2<f32>) -> vec3<f32> {
    let kind = i32(u.q.x);
    if (kind == 0) {
        return vec3<f32>(1.0);
    }
    let size = u.q.z;
    let dim = 1.0 - u.q.y;
    var x = pos.x;
    if (kind == 2) {
        // Shadow mask: every other row of dots is shifted by half a triad.
        let row = floor(pos.y / max(round(size * 0.67), 1.0));
        x += (row % 2.0) * floor(size * 0.5);
    }
    let stripe = i32(fract(x / size) * 3.0);
    var m = vec3<f32>(dim);
    if (stripe == 0) {
        m.r = 1.0;
    } else if (stripe == 1) {
        m.g = 1.0;
    } else {
        m.b = 1.0;
    }
    if (kind == 3) {
        // Slot mask: short vertical slots, staggered from one triad to the next.
        let triad = floor(pos.x / size);
        let y = pos.y + (triad % 2.0) * size;
        if (fract(y / (size * 2.0)) * size * 2.0 < max(size / 3.0, 1.0)) {
            m *= dim;
        }
    }
    return m;
}

fn grain(pos: vec2<f32>, frame: f32) -> f32 {
    var q = fract(vec3<f32>(pos, frame % 997.0) * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z) - 0.5;
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let size = u.globals.yz;
    let uv = warp(in.uv);
    let frame = floor(max(u.globals.x, 0.0) * FIELD_RATE + 0.5);

    // Rounded rectangle of the tube face (units of the image height), antialiased over a pixel.
    let half_size = vec2<f32>(size.x / size.y, 1.0) * 0.5;
    let radius = min(u.p.y, min(half_size.x, half_size.y));
    let d = abs((uv - 0.5) * half_size * 2.0) - half_size + radius;
    let distance = length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0) - radius;
    let inside = clamp(0.5 - distance * size.y, 0.0, 1.0);

    let shift = vec2<f32>(u.r.y / size.x, 0.0);
    let center = textureSampleLevel(input, smp, uv, 0.0);
    var c = signal(uv);
    if (u.r.y != 0.0) {
        c.r = signal(uv + shift).r;
        c.b = signal(uv - shift).b;
    }
    if (u.q.w > 0.0) {
        c += halo(uv) * u.q.w * 0.6;
    }
    c = max((c - 0.5) * u.t.w + 0.5, vec3<f32>(0.0));
    c = max(mix(vec3<f32>(dot(c, LUMA)), c, u.s.z), vec3<f32>(0.0));

    // Scanlines: bright beams are wider, so they show less. The quarter line offset keeps
    // them visible with two pixels per line.
    if (u.p.z > 0.0) {
        var lines = size.y * 0.5;
        if (u.p.w > 0.0) {
            lines = min(u.p.w, lines);
        }
        var offset = 0.25;
        if (u.s.w > 0.5) {
            offset += (frame % 2.0) * 0.5;
        }
        let beam = 0.5 - 0.5 * cos((uv.y * lines + offset) * TAU);
        let strength = u.p.z * (1.0 - 0.35 * clamp(dot(c, LUMA), 0.0, 1.0));
        c *= 1.0 - strength * (1.0 - beam);
    }
    c *= phosphor_mask(in.pos.xy);

    if (u.s.y > 0.0) {
        let bar = pow(0.5 + 0.5 * cos((uv.y - u.s.x) * TAU), 6.0);
        c *= 1.0 - u.s.y * 0.5 * bar;
    }
    if (u.r.z > 0.0) {
        let e = clamp(uv * (1.0 - uv) * 4.0, vec2<f32>(0.0), vec2<f32>(1.0));
        c *= mix(1.0, pow(e.x * e.y, 0.35), u.r.z);
    }
    if (u.r.w > 0.0) {
        c = max(c + grain(in.pos.xy, frame) * u.r.w * 0.6, vec3<f32>(0.0));
    }
    c *= u.t.rgb;
    return vec4<f32>(c * inside, mix(1.0, center.a, inside));
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        let look = style(p.int("style"));
        // Choice 0 follows the style, the others are the shader numbering shifted by one.
        let mask = match p.int("mask") {
            0 => look.mask,
            chosen => chosen - 1,
        };
        let interlace = p.bool("interlace");
        let mut scanlines = p.float("scanlines").clamp(0.0, 1.0);
        if interlace {
            // The two fields must stay visible even without scanlines.
            scanlines = scanlines.max(0.25);
        }
        let lines = if p.bool("follow_resolution") { 0.0 } else { p.float("lines").max(1.0) };
        let gain = p.float("brightness").max(0.0) * flicker_gain(p.float("flicker"), field(ctx.time));
        let hum_position = (ctx.time * p.float("hum_speed")).rem_euclid(1.0);
        Uniforms {
            p: [p.float("curvature").max(0.0), p.float("corner_radius").max(0.0), scanlines, lines],
            q: [
                mask as f32,
                p.float("mask_strength").clamp(0.0, 1.0),
                p.float("mask_size").max(3.0),
                p.float("glow").max(0.0),
            ],
            r: [
                p.float("softness").max(0.0),
                p.float("convergence"),
                p.float("vignette").clamp(0.0, 1.0),
                p.float("noise").max(0.0),
            ],
            s: [
                hum_position,
                p.float("hum_strength").clamp(0.0, 1.0),
                look.saturation,
                if interlace { 1.0 } else { 0.0 },
            ],
            t: [look.tint[0] * gain, look.tint[1] * gain, look.tint[2] * gain, p.float("contrast").max(0.0)],
            ..Default::default()
        }
    }

    fn time_dependent(params: &Params<'_>) -> bool {
        params.float("noise") > 0.0
            || params.float("flicker") > 0.0
            || (params.float("hum_strength") > 0.0 && params.float("hum_speed") != 0.0)
            || params.bool("interlace")
    }
}

fullscreen!("texture.crt", Crt);

#[cfg(test)]
mod tests {
    use super::{Crt, FIELD_RATE};
    use crate::Fullscreen;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    /// A CRT node on a white input.
    fn on_white(g: &mut History) -> NodeId {
        let c = add_node(g, "texture.color");
        param(g, c, "color", ParamValue::Color([1.0; 4]));
        let k = add_node(g, "texture.crt");
        link(g, c, k, "input");
        k
    }

    /// Turns every effect off: the PVM style without mask then returns its input.
    fn neutralize(g: &mut History, k: NodeId) {
        param(g, k, "style", ParamValue::Int(1));
        param(g, k, "mask", ParamValue::Int(1));
        for id in [
            "curvature", "corner_radius", "scanlines", "glow", "softness", "convergence", "vignette", "noise", "flicker",
            "hum_strength",
        ] {
            param(g, k, id, ParamValue::Float(0.0));
        }
        param(g, k, "brightness", ParamValue::Float(1.0));
        param(g, k, "contrast", ParamValue::Float(1.0));
    }

    #[test]
    fn crt_defaults_keep_a_white_input_bright() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let k = on_white(&mut g);
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        assert!(e.error(k).is_none(), "{:?}", e.error(k));
        let p = e.read_rgba8(k).unwrap().get_pixel(32, 18).0;
        assert!(p[0] > 60 && p[1] > 60 && p[2] > 60 && p[3] == 255, "{p:?}");
    }

    #[test]
    fn crt_curvature_blackens_the_corners() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let k = on_white(&mut g);
        neutralize(&mut g, k);
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let flat = e.read_rgba8(k).unwrap();
        assert!(flat.pixels().all(|p| p.0.iter().all(|&v| approx_eq(v, 255))), "neutral settings must pass through");
        param(&mut g, k, "curvature", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let curved = e.read_rgba8(k).unwrap();
        for (x, y) in [(0, 0), (63, 0), (0, 35), (63, 35)] {
            assert_eq!(curved.get_pixel(x, y).0, [0, 0, 0, 255], "corner {x},{y}");
        }
        assert!(curved.get_pixel(32, 18).0[0] > 250);
    }

    #[test]
    fn crt_each_effect_changes_the_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "texture.gradient");
        param(&mut g, source, "repeat", ParamValue::Int(8));
        let k = add_node(&mut g, "texture.crt");
        link(&mut g, source, k, "input");
        neutralize(&mut g, k);
        let time = 0.25;
        e.evaluate(g.graph(), time, &[k]).unwrap();
        let reference = e.read_rgba8(k).unwrap();
        let float = ParamValue::Float;
        let changes = [
            ("corner_radius", float(0.3), float(0.0)),
            ("scanlines", float(1.0), float(0.0)),
            ("mask", ParamValue::Int(2), ParamValue::Int(1)),
            ("mask", ParamValue::Int(3), ParamValue::Int(1)),
            ("mask", ParamValue::Int(4), ParamValue::Int(1)),
            ("glow", float(1.0), float(0.0)),
            ("softness", float(6.0), float(0.0)),
            ("convergence", float(4.0), float(0.0)),
            ("vignette", float(1.0), float(0.0)),
            ("noise", float(1.0), float(0.0)),
            ("flicker", float(1.0), float(0.0)),
            ("hum_strength", float(1.0), float(0.0)),
            ("interlace", ParamValue::Bool(true), ParamValue::Bool(false)),
            ("brightness", float(0.5), float(1.0)),
            ("contrast", float(1.8), float(1.0)),
            ("style", ParamValue::Int(3), ParamValue::Int(1)),
        ];
        for (id, on, off) in changes {
            param(&mut g, k, id, on.clone());
            e.evaluate(g.graph(), time, &[k]).unwrap();
            assert!(e.read_rgba8(k).unwrap() != reference, "{id} = {on:?} has no effect");
            param(&mut g, k, id, off);
        }
    }

    #[test]
    fn crt_monochrome_styles_tint_the_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let k = on_white(&mut g);
        neutralize(&mut g, k);
        param(&mut g, k, "mask", ParamValue::Int(0));
        param(&mut g, k, "style", ParamValue::Int(3));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let green = e.read_rgba8(k).unwrap().get_pixel(32, 18).0;
        assert!(green[1] > 250 && green[0] < 90 && green[2] < 110, "{green:?}");
        param(&mut g, k, "style", ParamValue::Int(4));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let amber = e.read_rgba8(k).unwrap().get_pixel(32, 18).0;
        assert!(amber[0] > 250 && approx_eq(amber[1], 176) && amber[2] < 50, "{amber:?}");
    }

    #[test]
    fn crt_interlace_alternates_the_fields() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let k = on_white(&mut g);
        neutralize(&mut g, k);
        param(&mut g, k, "interlace", ParamValue::Bool(true));
        let mut at = |time: f32| {
            e.evaluate(g.graph(), time, &[k]).unwrap();
            e.read_rgba8(k).unwrap()
        };
        let first = at(0.0);
        assert!(at(1.0 / 60.0) != first, "the second field equals the first one");
        assert!(at(2.0 / 60.0) == first, "the third field differs from the first one");
    }

    /// The grain and the field counter of the shader run at the Rust field rate.
    #[test]
    fn crt_shader_uses_the_field_rate_constant() {
        let line = Crt::FRAGMENT.lines().find(|l| l.starts_with("const FIELD_RATE")).expect("declared in the shader");
        assert!(line.ends_with(&format!("= {FIELD_RATE:?};")), "{line}");
        assert!(!Crt::FRAGMENT.contains("* 60.0"), "no hard-coded field rate");
    }

    #[test]
    fn crt_depends_on_time_only_with_an_animated_effect() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let k = on_white(&mut g);
        neutralize(&mut g, k);
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let report = e.evaluate(g.graph(), 1.0, &[k]).unwrap();
        assert!(!report.recomputed.contains(&k), "still image recomputed");
        param(&mut g, k, "noise", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 1.0, &[k]).unwrap();
        let report = e.evaluate(g.graph(), 2.0, &[k]).unwrap();
        assert!(report.recomputed.contains(&k), "grain frozen");
    }
}
