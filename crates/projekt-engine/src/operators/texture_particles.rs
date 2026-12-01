//! `texture.particles`: GPU particles in a persistent storage buffer.
//!
//! Two passes per frame:
//! 1. a compute pass ages and moves the living particles (animated curl noise, gravity,
//!    attraction, drag, velocity field) and respawns the dead particles from the luminance of
//!    the `emission` texture (probability according to luminance, color taken from the
//!    image);
//! 2. an additive render draws one quad per living particle (hard points or soft sprites),
//!    with size and fade according to age.
//!
//! The state (position, velocity, age, lifetime, color) stays in a storage buffer from one
//! frame to the next. A zeroed buffer only contains dead particles. The capacity is rounded
//! up to a power of two: changing `count` without crossing a tier does not reset the state.
//! Positions and velocities are in image coordinates (0 to 1, y pointing down).

use crate::{
    Target3d, Render3dConfig, Context, Draw, GpuState, Binding, Operator, OpResult, BindingKind, operator,
};

const PARTICLE_BYTES: u64 = 32;

const COMMON: &str = r#"
struct P { pos: vec2<f32>, vel: vec2<f32>, age: f32, life: f32, rg: u32, ba: u32 };
"#;

const SIMULATION: &str = r#"
@group(0) @binding(0) var<uniform> u: array<vec4<f32>, 8>;
@group(0) @binding(1) var<storage, read_write> ps: array<P>;
@group(0) @binding(2) var emission: texture_2d<f32>;
@group(0) @binding(3) var field: texture_2d<f32>;

fn pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}
fn rand01(base: u32, k: u32) -> f32 {
    return f32(pcg(base + k * 2654435761u) >> 8u) / 16777216.0;
}
fn h3(p: vec3<i32>) -> f32 {
    return f32(pcg((u32(p.x) * 73856093u) ^ (u32(p.y) * 19349663u) ^ (u32(p.z) * 83492791u)) >> 8u) / 16777216.0;
}
fn value_noise(p: vec3<f32>) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(h3(i), h3(i + vec3<i32>(1, 0, 0)), w.x), mix(h3(i + vec3<i32>(0, 1, 0)), h3(i + vec3<i32>(1, 1, 0)), w.x), w.y);
    let b = mix(mix(h3(i + vec3<i32>(0, 0, 1)), h3(i + vec3<i32>(1, 0, 1)), w.x), mix(h3(i + vec3<i32>(0, 1, 1)), h3(i + vec3<i32>(1, 1, 1)), w.x), w.y);
    return mix(a, b, w.z);
}
fn curl(pos: vec2<f32>, t: f32) -> vec2<f32> {
    let p = vec3<f32>(pos * u[3].y, t * u[3].z);
    let e = 0.1;
    let dx = value_noise(p + vec3<f32>(e, 0.0, 0.0)) - value_noise(p - vec3<f32>(e, 0.0, 0.0));
    let dy = value_noise(p + vec3<f32>(0.0, e, 0.0)) - value_noise(p - vec3<f32>(0.0, e, 0.0));
    return vec2<f32>(dy, -dx) / (2.0 * e);
}

// u[0] = (dt, time, count, seed) ; u[1] = (emission prob, explosion prob, contrast, threshold)
// u[2] = (life, life variation, speed, explosion speed) ; u[3] = (noise strength, scale, speed, drag)
// u[4] = (gravity x, gravity y, attractor x, attractor y) ; u[5] = (attraction, field strength, offset, aspect)
// u[6] = (speed variation, 1, 0, 0)
@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if i >= u32(u[0].z) { return; }
    var p = ps[i];
    let dt = u[0].x;

    if p.age < p.life {
        p.age += dt;
        if p.age >= p.life {
            p.age = 0.0;
            p.life = 0.0;
            ps[i] = p;
            return;
        }
        var a = vec2<f32>(u[4].x, u[4].y);
        let d = vec2<f32>(u[4].z, u[4].w) - p.pos;
        a += d / max(length(d), 0.05) * u[5].x;
        a += curl(p.pos, u[0].y) * u[3].x;
        let cd = vec2<f32>(textureDimensions(field));
        let c = vec2<i32>(clamp(p.pos, vec2<f32>(0.0), vec2<f32>(0.9999)) * cd);
        if p.pos.x >= 0.0 && p.pos.x < 1.0 && p.pos.y >= 0.0 && p.pos.y < 1.0 {
            a += (textureLoad(field, c, 0).xy - vec2<f32>(u[5].z)) * u[5].y;
        }
        p.vel += a * dt;
        p.vel *= exp(-u[3].w * dt);
        p.pos += p.vel * dt;
        ps[i] = p;
        return;
    }

    // Dead particle: spawn attempt.
    let base = pcg(i ^ pcg(bitcast<u32>(u[0].w)));
    let roll = rand01(base, 0u);
    if roll >= u[1].x + u[1].y { return; }
    let explosion = roll < u[1].y;
    let uv = vec2<f32>(rand01(base, 1u), rand01(base, 2u));
    let dim = vec2<f32>(textureDimensions(emission));
    let c = textureLoad(emission, vec2<i32>(min(uv * dim, dim - vec2<f32>(1.0))), 0);
    let lum = dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)) * c.a;
    if lum <= u[1].w { return; }
    let prob = pow(clamp(lum, 0.0, 1.0), u[1].z);
    if rand01(base, 3u) >= prob { return; }

    let angle = rand01(base, 4u) * 6.2831853;
    var speed = u[2].z * (1.0 - u[6].x * rand01(base, 5u));
    if explosion { speed = u[2].w * (0.5 + 0.5 * rand01(base, 5u)); }
    p.pos = uv;
    p.vel = vec2<f32>(cos(angle) / u[5].w, sin(angle)) * speed;
    p.age = 0.0;
    p.life = max(u[2].x * (1.0 - u[2].y * rand01(base, 6u)), 0.01);
    let rgb = c.rgb * u[6].y;
    p.rg = pack2x16float(rgb.xy);
    p.ba = pack2x16float(vec2<f32>(rgb.z, 1.0));
    ps[i] = p;
}
"#;

const RENDER: &str = r#"
@group(0) @binding(0) var<uniform> r: array<vec4<f32>, 4>;
@group(0) @binding(1) var<storage, read> ps: array<P>;

struct S { @builtin(position) pos: vec4<f32>, @location(0) q: vec2<f32>, @location(1) c: vec4<f32> };

// r[0] = (count, mode, start size, end size) ; r[1] = (fade in, fade out, intensity, 0)
// r[2] = (width, height, 0, 0)
@vertex
fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> S {
    var o: S;
    o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    o.q = vec2<f32>(0.0);
    o.c = vec4<f32>(0.0);
    let p = ps[ii];
    if !(p.age < p.life) { return o; }
    let t = p.age / p.life;
    let fade = clamp(t / max(r[1].x, 0.0001), 0.0, 1.0) * clamp((1.0 - t) / max(r[1].y, 0.0001), 0.0, 1.0);
    var size = mix(r[0].z, r[0].w, t);
    if r[0].y < 0.5 { size = max(size, 2.0); }
    var quad_corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    );
    let q = quad_corners[vi];
    let quad_center = vec2<f32>(p.pos.x * 2.0 - 1.0, 1.0 - p.pos.y * 2.0);
    o.pos = vec4<f32>(quad_center + q * size / vec2<f32>(r[2].x, r[2].y), 0.0, 1.0);
    o.q = q;
    let rg = unpack2x16float(p.rg);
    let ba = unpack2x16float(p.ba);
    o.c = vec4<f32>(vec3<f32>(rg.x, rg.y, ba.x) * r[1].z * fade, fade);
    return o;
}

@fragment
fn fs(in: S) -> @location(0) vec4<f32> {
    var a = 1.0;
    if r[0].y > 0.5 {
        let d = length(in.q);
        if d >= 1.0 { discard; }
        let k = 1.0 - d;
        a = k * k * (3.0 - 2.0 * k);
    }
    return vec4<f32>(in.c.rgb * a, in.c.a * a);
}
"#;

#[derive(Default)]
pub struct Particles {
    state: GpuState,
    last_time: Option<f32>,
    image: u32,
    previous_explosion: f32,
}

fn capacity(count: u32) -> u32 {
    count.clamp(1, 1_000_000).next_power_of_two()
}

impl Operator for Particles {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let p = &ctx.params;
        let count = p.int("count").clamp(1, 1_000_000) as u32;
        let (width, height) = (output.width as f32, output.height as f32);

        let dt = match self.last_time {
            None => 1.0 / 60.0,
            Some(t) => (ctx.time - t).clamp(0.0, 0.1),
        };
        self.last_time = Some(ctx.time);
        self.image = self.image.wrapping_add(1);

        let explosion = p.float("explosion");
        let triggered = self.previous_explosion < 0.5 && explosion >= 0.5;
        self.previous_explosion = explosion;

        let count_f = count as f32;
        let prob = (p.float("rate") * dt / count_f).clamp(0.0, 1.0);
        let explosion_prob = if triggered { (p.int("explosion_count").max(0) as f32 / count_f).clamp(0.0, 1.0) } else { 0.0 };
        let seed = f32::from_bits(self.image);
        let sim: [f32; 32] = [
            dt, ctx.time, count_f, seed,
            prob, explosion_prob, p.float("contrast"), p.float("threshold"),
            p.float("life"), p.float("life_random"), p.float("speed"), p.float("explosion_speed"),
            p.float("noise_strength"), p.float("noise_scale"), p.float("noise_speed"), p.float("trail"),
            p.float("gravity_x"), p.float("gravity_y"), p.float("attractor_x"), p.float("attractor_y"),
            p.float("attraction"), p.float("force_field"), p.float("field_offset"), width / height,
            p.float("speed_random"), 1.0, 0.0, 0.0,
            0.0, 0.0, 0.0, 0.0,
        ];
        let render_data: [f32; 16] = [
            count_f, p.int("render") as f32, p.float("start_size"), p.float("end_size"),
            p.float("fade_in"), p.float("fade_out"), p.float("intensity"), 0.0,
            width, height, 0.0, 0.0,
            0.0, 0.0, 0.0, 0.0,
        ];

        let (buffer, _) = self.state.storage_buffer(
            ctx.device,
            "particles",
            u64::from(capacity(count)) * PARTICLE_BYTES,
        );

        let pipeline_sim = ctx.compute_pipeline(
            "texture.particles.simulation",
            "main",
            &[
                BindingKind::Uniform,
                BindingKind::Storage { read_only: false },
                BindingKind::Texture,
                BindingKind::Texture,
            ],
            || format!("{COMMON}{SIMULATION}"),
        )?;
        let emission = ctx.view_or_empty("emission");
        let field_view = ctx.view_or_empty("field");
        ctx.compute(
            &pipeline_sim,
            &[
                Binding::Uniform(bytemuck::bytes_of(&sim)),
                Binding::Storage(buffer),
                Binding::Texture(&emission),
                Binding::Texture(&field_view),
            ],
            [count.div_ceil(256), 1, 1],
        );

        let mut config = Render3dConfig::new(ctx.output_format());
        config.depth = false;
        config.additive = true;
        config.bindings = vec![BindingKind::Uniform, BindingKind::Storage { read_only: true }];
        let render_pipeline = ctx.pipeline_3d("texture.particles.render", &config, || format!("{COMMON}{RENDER}"))?;
        ctx.draw_3d(
            &render_pipeline,
            &Target3d { color: &output.view, depth: None, background: [0.0, 0.0, 0.0, 0.0] },
            &[Binding::Uniform(bytemuck::bytes_of(&render_data)), Binding::Storage(buffer)],
            &Draw { vertices: &[], indices: None, vertex_count: 6, instance_count: count },
        );
        Ok(OpResult::Image)
    }
}

operator!("texture.particles", Particles);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn scene(g: &mut History, color: [f32; 4]) -> (NodeId, NodeId) {
        let src = add_node(g, "texture.color");
        param(g, src, "color", ParamValue::Color(color));
        let part = add_node(g, "texture.particles");
        link_emission(g, src, part);
        param(g, part, "count", ParamValue::Int(5000));
        param(g, part, "rate", ParamValue::Float(2_000_000.0));
        param(g, part, "life", ParamValue::Float(10.0));
        param(g, part, "life_random", ParamValue::Float(0.0));
        param(g, part, "fade_in", ParamValue::Float(0.0));
        param(g, part, "fade_out", ParamValue::Float(0.0));
        param(g, part, "start_size", ParamValue::Float(4.0));
        param(g, part, "end_size", ParamValue::Float(4.0));
        param(g, part, "intensity", ParamValue::Float(1.0));
        (src, part)
    }

    fn link_emission(g: &mut History, src: NodeId, part: NodeId) {
        link(g, src, part, "emission");
    }

    fn count_bright(e: &mut crate::Engine, n: NodeId) -> usize {
        e.read_rgba8(n).unwrap().pixels().filter(|p| p.0[0] > 8 || p.0[1] > 8 || p.0[2] > 8).count()
    }

    #[test]
    fn emission_from_a_black_texture_emits_nothing() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, part) = scene(&mut g, [0.0, 0.0, 0.0, 1.0]);
        for i in 0..5 {
            e.evaluate(g.graph(), i as f32 / 60.0, &[part]).unwrap();
        }
        assert_eq!(e.error(part), None);
        assert_eq!(count_bright(&mut e, part), 0);
    }

    #[test]
    fn emission_from_a_white_texture_fills() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, part) = scene(&mut g, [1.0, 1.0, 1.0, 1.0]);
        for i in 0..5 {
            e.evaluate(g.graph(), i as f32 / 60.0, &[part]).unwrap();
        }
        assert_eq!(e.error(part), None);
        let total = e.size(part).map_or(0, |(l, h)| (l * h) as usize);
        let n = count_bright(&mut e, part);
        assert!(n * 2 > total, "{n} lit pixels out of {total}");
    }

    #[test]
    fn state_persists_from_one_frame_to_the_next() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (src, part) = scene(&mut g, [1.0, 1.0, 1.0, 1.0]);
        for i in 0..5 {
            e.evaluate(g.graph(), i as f32 / 60.0, &[part]).unwrap();
        }
        let before = count_bright(&mut e, part);
        assert!(before > 0);
        // The source turns black: no more births, the living particles remain.
        param(&mut g, src, "color", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        for i in 5..8 {
            e.evaluate(g.graph(), i as f32 / 60.0, &[part]).unwrap();
        }
        let after = count_bright(&mut e, part);
        assert!(after * 2 > before, "before {before}, after {after}");
    }

    #[test]
    fn explosion_emits_a_burst() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, part) = scene(&mut g, [1.0, 1.0, 1.0, 1.0]);
        param(&mut g, part, "rate", ParamValue::Float(0.0));
        param(&mut g, part, "explosion_count", ParamValue::Int(5000));
        e.evaluate(g.graph(), 0.0, &[part]).unwrap();
        e.evaluate(g.graph(), 1.0 / 60.0, &[part]).unwrap();
        assert_eq!(count_bright(&mut e, part), 0);
        param(&mut g, part, "explosion", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 2.0 / 60.0, &[part]).unwrap();
        e.evaluate(g.graph(), 3.0 / 60.0, &[part]).unwrap();
        assert!(count_bright(&mut e, part) > 100);
    }

    /// Benchmark: 1 million particles at 1080p. Run by hand:
    /// `cargo test -p projekt-engine --release mesure_un_million -- --ignored --nocapture`.
    #[test]
    #[ignore = "performance benchmark, run by hand"]
    fn benchmark_one_million_particles_at_1080p() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (src, part) = scene(&mut g, [1.0, 1.0, 1.0, 1.0]);
        for n in [src, part] {
            param(&mut g, n, "tex_resolution", ParamValue::Int(2));
            param(&mut g, n, "tex_width", ParamValue::Int(1920));
            param(&mut g, n, "tex_height", ParamValue::Int(1080));
        }
        param(&mut g, part, "count", ParamValue::Int(1_000_000));
        param(&mut g, part, "rate", ParamValue::Float(300_000.0));
        param(&mut g, part, "life", ParamValue::Float(4.0));
        param(&mut g, part, "render", ParamValue::Int(1));
        param(&mut g, part, "start_size", ParamValue::Float(3.0));
        param(&mut g, part, "end_size", ParamValue::Float(3.0));
        // Warm-up: fill the buffer (4 s of life, 300,000 per second).
        for i in 0..300 {
            e.evaluate(g.graph(), i as f32 / 60.0, &[part]).unwrap();
        }
        let _ = e.read_rgba8(part).unwrap();
        let frames = 120;
        let start = std::time::Instant::now();
        for i in 0..frames {
            e.evaluate(g.graph(), (300 + i) as f32 / 60.0, &[part]).unwrap();
        }
        let _ = e.read_rgba8(part).unwrap(); // waits for the GPU to finish
        let ms = start.elapsed().as_secs_f64() * 1000.0 / frames as f64;
        println!("PERF particles: 1,000,000 particles, 1920x1080, {ms:.2} ms per frame ({:.0} frames/s)", 1000.0 / ms);
        assert_eq!(e.error(part), None);
    }
}
