//! WGSL compute shader written by the user, with a state kept from one frame to the next.
//!
//! The contract of the code is described in `docs/dev/td/compute.md`.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Default code: points carried by a flow, which leave trails. It shows the state, the previous
/// image and the two kinds of passes. The color of a point depends only on its pixel, so that two
/// points on the same pixel give the same image whatever the order the GPU draws them in.
const DEFAULT_CODE: &str = "// Points carried by a flow, with trails.
// Pass 0 runs for each pixel, pass 1 for each element of `state`.
// p1: speed, p2: finer swirls, p3: shorter trails, c1 and c2: colors.

fn random(n: u32) -> f32 {
    let s = n * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return f32(((w >> 22u) ^ w) >> 8u) / 16777216.0;
}

fn wave(q: vec2<f32>, k: vec2<f32>, phase: f32) -> vec2<f32> {
    return vec2<f32>(k.y, -k.x) * cos(dot(k, q) + phase);
}

fn flow(point: vec2<f32>) -> vec2<f32> {
    let q = point * (9.0 + p2);
    return wave(q, vec2<f32>(0.9, 0.5), time * 0.21)
        + wave(q, vec2<f32>(-0.6, 1.3), time * -0.17)
        + 0.5 * wave(q, vec2<f32>(2.1, -1.4), time * 0.33);
}

fn compute(id: vec3<u32>) {
    if (pass_index == 0u) {
        // The previous image, a little darker.
        let trail = textureLoad(previous, id.xy, 0).rgb * exp(-dt * (2.0 + p3));
        textureStore(output, id.xy, vec4<f32>(trail, 1.0));
        return;
    }
    // xy: position (the image is 1 high), z: seconds left to live.
    let size = vec2<f32>(resolution.x / resolution.y, 1.0);
    var point = state[id.x];
    if (frame == 0u || point.z <= 0.0) {
        let seed = id.x * 3u + frame * 2654435761u;
        let place = vec2<f32>(random(seed), random(seed + 1u));
        point = vec4<f32>(place * size, 6.0 * random(seed + 2u), 0.0);
    }
    point = vec4<f32>(point.xy + flow(point.xy) * dt * 0.05 * (1.0 + p1), point.z - dt, 0.0);
    let pixel = floor(point.xy * resolution.y);
    if (any(pixel < vec2<f32>(0.0)) || any(pixel >= resolution)) {
        // Out of the image: born again elsewhere at the next frame.
        state[id.x] = vec4<f32>(0.0);
        return;
    }
    state[id.x] = point;

    let speed = length(flow(pixel / resolution.y));
    let color = mix(c2, c1, smoothstep(0.3, 2.4, speed)) * (0.25 + 0.5 * speed);
    textureStore(output, vec2<u32>(pixel), vec4<f32>(color.rgb, 1.0));
}
";

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("texture.compute", "texture").stateful()
        .with_optional_input("a", PortType::Texture)
        .with_optional_input("b", PortType::Texture)
        .with_optional_input("c", PortType::Texture)
        .with_optional_input("d", PortType::Texture)
        .with_optional_input("channels", PortType::Channels)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("code", ParamValue::Text(DEFAULT_CODE.into())))
        // Every pixel, every element, pixels then elements, elements then pixels.
        .with_param(ParamDef::new("grid", ParamValue::Int(2)).choices(4))
        // Elements of `state`; the engine also caps them to what the GPU accepts.
        .with_param(ParamDef::new("count", ParamValue::Int(16_384)).range(1.0, 16_777_216.0))
        .with_param(ParamDef::new("passes", ParamValue::Int(2)).range(1.0, 16.0))
        // While true, the state is held at zero and `frame` at 0.
        .with_param(ParamDef::new("reset", ParamValue::Bool(false)));
    for i in 1..=16 {
        def = def.with_param(ParamDef::new(&format!("p{i}"), ParamValue::Float(0.0)));
    }
    def.with_param(ParamDef::new("c1", ParamValue::Color([1.0, 0.42, 0.12, 1.0])))
        .with_param(ParamDef::new("c2", ParamValue::Color([0.08, 0.35, 1.0, 1.0])))
}

define_node!(definition);
