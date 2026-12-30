//! `texture.shader`: WGSL shader written by the user, recompiled on every code change.
//! Invalid code does not stop rendering: the error is carried by the node, which keeps its
//! last valid image. Its loops are bounded (see `shader_guard.rs`): an endless one is cut and
//! reported as a warning of the node.

use crate::fullscreen::header;
use crate::{Context, Operator, Params, FullscreenPipeline, OpResult, Uniforms, operator};

/// Shader node preamble, added AFTER the user code: this way the line numbers reported by
/// naga are those of the entered code.
///
/// User code contract:
/// - it defines `fn image(uv: vec2<f32>, t: f32) -> vec4<f32>` (`uv` has its origin at the top
///   left), like the registry's default code; the legacy `fn effect(uv)` is still accepted
///   through [`EFFECT_ADAPTER`];
/// - `t` is the time in seconds, it is `u.q.x`; the preamble passes it on every frame;
/// - `p1`..`p16` are the node parameters (`u.p`, `u.r`, then `u.v` and `u.w`, four each), `c1`
///   and `c2` its two RGBA colors (`u.s`, `u.t`), `a`, `b`, `c` and `d` the inputs,
///   `smp` the sampler and `sample_texture(tex, uv)` reads a texture;
/// - `u` (uniforms) is visible to the code: reading the time through `u.q` is recognized as
///   a time dependency (see [`uses_time`]).
const SHADER_PREAMBLE: &str = r#"
var<private> p1: f32;
var<private> p2: f32;
var<private> p3: f32;
var<private> p4: f32;
var<private> p5: f32;
var<private> p6: f32;
var<private> p7: f32;
var<private> p8: f32;
var<private> p9: f32;
var<private> p10: f32;
var<private> p11: f32;
var<private> p12: f32;
var<private> p13: f32;
var<private> p14: f32;
var<private> p15: f32;
var<private> p16: f32;
var<private> c1: vec4<f32>;
var<private> c2: vec4<f32>;

fn sample_texture(tex: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(tex, smp, uv, 0.0);
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    p1 = u.p.x;
    p2 = u.p.y;
    p3 = u.p.z;
    p4 = u.p.w;
    p5 = u.r.x;
    p6 = u.r.y;
    p7 = u.r.z;
    p8 = u.r.w;
    p9 = u.v.x;
    p10 = u.v.y;
    p11 = u.v.z;
    p12 = u.v.w;
    p13 = u.w.x;
    p14 = u.w.y;
    p15 = u.w.z;
    p16 = u.w.w;
    c1 = u.s;
    c2 = u.t;
    return image(in.uv, u.q.x);
}
"#;

/// Compatibility: projects saved before the `fn image(uv, t)` contract still carry the
/// registry's old default code (`fn effect(uv)`); this adapter forwards to it.
const EFFECT_ADAPTER: &str = r#"
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return effect(uv); }
"#;

const INPUTS: &[&str] = &["a", "b", "c", "d"];

/// Assembles the complete module of a shader node.
fn shader_source(user_code: &str) -> String {
    let mut s = String::with_capacity(user_code.len() + 1500);
    s.push_str(user_code);
    s.push('\n');
    if !user_code.contains("fn image") && user_code.contains("fn effect") {
        s.push_str(EFFECT_ADAPTER);
    }
    s.push_str(&header(INPUTS));
    s.push_str(SHADER_PREAMBLE);
    s
}

/// True if the code reads the time, and so must be recomputed every frame: the `t` parameter
/// (outside the signature) or `u.q` (`u.q.x` included). Tokens are words separated by any
/// character that is neither a letter, a digit, `_` nor `.`.
fn uses_time(code: &str) -> bool {
    let without_signature = code.replace("t: f32", "");
    let mut word = String::new();
    let mut found = false;
    for c in without_signature.chars().chain(std::iter::once(' ')) {
        if c.is_alphanumeric() || c == '_' || c == '.' {
            word.push(c);
        } else {
            if word == "t" || word == "u.q" || word.starts_with("u.q.") {
                found = true;
            }
            word.clear();
        }
    }
    found
}

#[derive(Default)]
struct Shader {
    /// Code and format already attempted (successful or not): compilation only happens on change.
    attempted: Option<(String, wgpu::TextureFormat)>,
    /// Result of the last compilation (the pipeline is specific to the node: user code).
    compile: Option<Result<FullscreenPipeline, String>>,
}

impl Operator for Shader {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        uses_time(&params.text("code"))
    }

    fn warning(&self) -> Option<String> {
        self.compile.as_ref()?.as_ref().ok()?.loop_warning()
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let code = ctx.params.text("code");
        let format = ctx.output_format();
        if self.attempted.as_ref().is_none_or(|(c, f)| *c != code || *f != format) {
            self.compile = Some(FullscreenPipeline::compile_guarded(
                ctx.device,
                "projekt.user_shader",
                &shader_source(&code),
                INPUTS.len(),
                format,
            ));
            self.attempted = Some((code, format));
        }
        // Code in error: nothing is redrawn, the last valid image remains.
        let pipeline = match self.compile.as_ref() {
            Some(Ok(p)) => p,
            Some(Err(e)) => return Err(e.clone()),
            None => return Ok(OpResult::Unchanged),
        };
        let p = |n: &str| ctx.params.float(n);
        let u = Uniforms {
            p: [p("p1"), p("p2"), p("p3"), p("p4")],
            q: [ctx.time, 0.0, 0.0, 0.0],
            r: [p("p5"), p("p6"), p("p7"), p("p8")],
            s: ctx.params.color("c1"),
            t: ctx.params.color("c2"),
            v: [p("p9"), p("p10"), p("p11"), p("p12")],
            w: [p("p13"), p("p14"), p("p15"), p("p16")],
            globals: [ctx.time, output.width as f32, output.height as f32, ctx.dt],
        };
        let views: Vec<wgpu::TextureView> = INPUTS.iter().map(|name| ctx.view_or_empty(name)).collect();
        let refs: Vec<&wgpu::TextureView> = views.iter().collect();
        ctx.draw(pipeline, &output.view, &u, &refs);
        Ok(OpResult::Image)
    }
}

operator!("texture.shader", Shader);

#[cfg(test)]
mod tests {
    use super::uses_time;

    #[test]
    fn time_is_detected_by_t_or_u_q() {
        assert!(uses_time("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(t); }"));
        assert!(uses_time("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(u.q.x); }"));
        assert!(uses_time("fn image(uv: vec2<f32>, x: f32) -> vec4<f32> { return vec4<f32>(u.q); }"));
        assert!(!uses_time("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(uv, 0.0, 1.0); }"));
        assert!(!uses_time("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(u.p.x); }"));
    }
}
