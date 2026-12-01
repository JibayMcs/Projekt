//! `texture.noise`: 3D value noise (x, y, time), animated if the speed is not zero.

use crate::{Context, Params, Fullscreen, Uniforms, fullscreen};

struct Noise;

impl Fullscreen for Noise {
    // u.p = (scale, animated time, seed, 0)
    const FRAGMENT: &'static str = r#"
fn hash(c: vec3<f32>) -> f32 {
    var q = fract(c * 0.1031 + u.p.z * 0.0137);
    q = q + dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}

fn value_noise(c: vec3<f32>) -> f32 {
    let i = floor(c);
    let f = fract(c);
    let w = f * f * (3.0 - 2.0 * f);
    let n000 = hash(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = hash(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hash(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hash(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hash(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hash(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hash(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hash(i + vec3<f32>(1.0, 1.0, 1.0));
    return mix(
        mix(mix(n000, n100, w.x), mix(n010, n110, w.x), w.y),
        mix(mix(n001, n101, w.x), mix(n011, n111, w.x), w.y),
        w.z);
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let n = value_noise(vec3<f32>(in.uv * u.p.x * vec2<f32>(1.7777778, 1.0), u.p.y));
    return vec4<f32>(n, n, n, 1.0);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms::p([p.float("scale"), ctx.time * p.float("speed"), p.int("seed") as f32, 0.0])
    }

    fn time_dependent(params: &Params<'_>) -> bool {
        params.float("speed") != 0.0
    }
}

fullscreen!("texture.noise", Noise);
