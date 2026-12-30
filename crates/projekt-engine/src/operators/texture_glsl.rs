//! `texture.glsl`: GLSL 450 fragment written by the user, translated to WGSL by naga
//! (`glsl-in` frontend), then compiled like `texture.shader`. Same contract: invalid code
//! does not stop rendering, the error is carried by the node, which keeps its last valid
//! image. naga errors are mapped back to the lines of the entered code. The loops are bounded
//! like those of `texture.shader`.
//!
//! User code contract:
//! - `vec4 image(vec2 uv, float t)` (`uv` has its origin at the top left, `t` is the time in
//!   seconds), or Shadertoy style `void mainImage(out vec4 fragColor, in vec2 fragCoord)`
//!   (`fragCoord` in pixels, origin at the bottom left);
//! - aliases: `p1`..`p16` (node parameters), `c1` and `c2` (its two colors, vec4), `iTime`, `iResolution` (vec3), `iDt` (seconds since the previous frame), `iChannel0`
//!   to `iChannel3` (the inputs `a`, `b`, `c` and `d`, to be used with `texture(iChannel0, uv)`);
//! - `texture(sampler2D(a, smp), uv)` remains possible to write the access explicitly.

use naga::ShaderStage;
use naga::back::wgsl::{WriterFlags, write_string};
use naga::front::glsl::{Frontend, Options};
use naga::valid::{Capabilities, ValidationFlags, Validator};

use crate::fullscreen::header;
use crate::{Context, Operator, Params, FullscreenPipeline, OpResult, Uniforms, operator};

const INPUTS: &[&str] = &["a", "b", "c", "d"];

/// GLSL header, added BEFORE the user code. Its lines are subtracted from the reported
/// numbers: line 1 of the entered code is the one following this header.
const PREAMBLE: &str = "\
#version 450
layout(set = 0, binding = 0) uniform Uniforms { vec4 p; vec4 q; vec4 r; vec4 globals; vec4 s; vec4 t; vec4 v; vec4 w; } u;
layout(set = 0, binding = 1) uniform sampler smp;
layout(set = 0, binding = 2) uniform texture2D a;
layout(set = 0, binding = 3) uniform texture2D b;
layout(set = 0, binding = 4) uniform texture2D c;
layout(set = 0, binding = 5) uniform texture2D d;
layout(location = 0) in vec2 screen_uv;
layout(location = 0) out vec4 screen_color;
#define p1 (u.p.x)
#define p2 (u.p.y)
#define p3 (u.p.z)
#define p4 (u.p.w)
#define p5 (u.r.x)
#define p6 (u.r.y)
#define p7 (u.r.z)
#define p8 (u.r.w)
#define p9 (u.v.x)
#define p10 (u.v.y)
#define p11 (u.v.z)
#define p12 (u.v.w)
#define p13 (u.w.x)
#define p14 (u.w.y)
#define p15 (u.w.z)
#define p16 (u.w.w)
#define c1 (u.s)
#define c2 (u.t)
#define iTime (u.globals.x)
#define iResolution vec3(u.globals.y, u.globals.z, 1.0)
#define iDt (u.globals.w)
#define iChannel0 sampler2D(a, smp)
#define iChannel1 sampler2D(b, smp)
#define iChannel2 sampler2D(c, smp)
#define iChannel3 sampler2D(d, smp)
";

/// Entry point added AFTER the user code, depending on the function it defines.
const IMAGE_TAIL: &str = "
void main() {
    screen_color = image(screen_uv, iTime);
}
";

const MAIN_IMAGE_TAIL: &str = "
void main() {
    vec4 c = vec4(0.0);
    mainImage(c, vec2(screen_uv.x, 1.0 - screen_uv.y) * iResolution.xy);
    screen_color = c;
}
";

/// Translates the user code to WGSL. The error is a message with the line of the entered code.
pub(crate) fn translate(code: &str) -> Result<String, String> {
    let tail = if code.contains("mainImage(") {
        MAIN_IMAGE_TAIL
    } else if code.contains("image(") {
        IMAGE_TAIL
    } else {
        return Err(projekt_i18n::t!("engine.glsl.function_missing"));
    };
    let source = format!("{PREAMBLE}{code}\n{tail}");
    let module = Frontend::default()
        .parse(&Options::from(ShaderStage::Fragment), &source)
        .map_err(|e| naga_errors(&e.errors, &source, code))?;
    let info = Validator::new(ValidationFlags::default(), Capabilities::empty())
        .validate(&module)
        .map_err(|e| format!("glsl : {e}"))?;
    write_string(&module, &info, WriterFlags::empty()).map_err(|e| format!("glsl : {e}"))
}

/// 1-based column of the byte offset `byte` of `source`, counted in characters. naga gives byte
/// positions, while the editor (and naga's own WGSL reports) count characters: a multi-byte
/// character before the error must not shift the column.
fn char_column(source: &str, byte: usize) -> usize {
    let byte = byte.min(source.len());
    let line_start = source[..byte].rfind('\n').map_or(0, |i| i + 1);
    source[line_start..byte].chars().count() + 1
}

/// Maps naga errors (byte positions in the full source) back to the lines of the entered
/// code. Errors located in the header or after the code say so.
fn naga_errors(errors: &[naga::front::glsl::Error], source: &str, code: &str) -> String {
    let preamble_lines = PREAMBLE.matches('\n').count();
    let code_lines = code.matches('\n').count() + 1;
    let messages: Vec<String> = errors
        .iter()
        .map(|e| {
            let Some(byte) = e.meta.to_range().map(|r| r.start) else {
                return format!("glsl : {}", e.kind);
            };
            let before = &source[..byte.min(source.len())];
            let line = before.matches('\n').count() + 1;
            let column = char_column(source, byte);
            if line > preamble_lines && line <= preamble_lines + code_lines {
                format!("glsl:{}:{column}: {}", line - preamble_lines, e.kind)
            } else if line <= preamble_lines {
                projekt_i18n::t!("engine.glsl.header_error", kind = e.kind)
            } else {
                projekt_i18n::t!("engine.glsl.tail_error", kind = e.kind)
            }
        })
        .collect();
    messages.join("\n")
}

/// True if the code reads the time: alias `iTime`, `u.globals`, or the `t` parameter of
/// `image` used in its body. Recomputed every frame in these cases.
fn uses_time(code: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.split(|c: char| !(c.is_alphanumeric() || c == '_')).map(str::to_string).collect()
    };
    if code.contains("u.globals") || words(code).iter().any(|m| m == "iTime") {
        return true;
    }
    let Some(start) = code.find("image(") else { return false };
    let args = &code[start + "image(".len()..];
    let Some(args) = args.find(')').map(|i| &args[..i]) else { return false };
    let Some(name) = args.split(',').nth(1).and_then(|a| a.split_whitespace().last()) else { return false };
    let Some(body) = code[start..].find('{').map(|i| &code[start + i..]) else { return false };
    words(body).iter().any(|m| m == name)
}

#[derive(Default)]
struct Glsl {
    /// Code and format already attempted (successful or not): translation only happens on change.
    attempted: Option<(String, wgpu::TextureFormat)>,
    /// Result of the last translation and compilation.
    compile: Option<Result<FullscreenPipeline, String>>,
}

impl Operator for Glsl {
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
            self.compile = Some(translate(&code).and_then(|wgsl| {
                FullscreenPipeline::compile_with(
                    ctx.device,
                    "projekt.user_glsl",
                    &header(INPUTS),
                    &wgsl,
                    "main",
                    INPUTS.len(),
                    format,
                )
            }));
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
            r: [p("p5"), p("p6"), p("p7"), p("p8")],
            s: ctx.params.color("c1"),
            t: ctx.params.color("c2"),
            v: [p("p9"), p("p10"), p("p11"), p("p12")],
            w: [p("p13"), p("p14"), p("p15"), p("p16")],
            globals: [ctx.time, output.width as f32, output.height as f32, ctx.dt],
            ..Default::default()
        };
        let views: Vec<wgpu::TextureView> = INPUTS.iter().map(|name| ctx.view_or_empty(name)).collect();
        let refs: Vec<&wgpu::TextureView> = views.iter().collect();
        ctx.draw(pipeline, &output.view, &u, &refs);
        Ok(OpResult::Image)
    }
}

operator!("texture.glsl", Glsl);

#[cfg(test)]
mod tests {
    use super::{char_column, translate, uses_time};
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn time_is_detected() {
        assert!(uses_time("vec4 image(vec2 uv, float t) { return vec4(t); }"));
        assert!(uses_time("vec4 image(vec2 uv, float t) { return vec4(iTime); }"));
        assert!(uses_time("vec4 image(vec2 uv, float x) { return vec4(x); }"));
        assert!(!uses_time("vec4 image(vec2 uv, float t) { return vec4(uv, 0.0, 1.0); }"));
        assert!(!uses_time("vec4 image(vec2 uv, float t) { return vec4(p1); }"));
    }

    #[test]
    fn valid_code_translates_to_wgsl() {
        let wgsl = translate("vec4 image(vec2 uv, float t) { return vec4(uv, 0.0, 1.0); }").expect("translation");
        assert!(wgsl.contains("@fragment"), "{wgsl}");
        assert!(wgsl.contains("@location(0)"), "{wgsl}");
    }

    #[test]
    fn error_reported_at_the_code_line() {
        let code = "vec4 image(vec2 uv, float t) {\n    return vec4(inconnue, 1.0, 1.0, 1.0);\n}";
        let msg = translate(code).expect_err("invalid code");
        assert!(msg.contains("glsl:2:"), "line 2 expected : {msg}");
        assert!(msg.contains("inconnue"), "{msg}");
    }

    #[test]
    fn missing_function_reported() {
        let msg = translate("vec4 autre(vec2 uv) { return vec4(uv, 0.0, 1.0); }").expect_err("missing");
        assert!(msg.contains("image"), "{msg}");
    }

    #[test]
    fn valid_glsl_renders_an_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = add_node(&mut g, "texture.glsl");
        param(
            &mut g,
            s,
            "code",
            ParamValue::Text("vec4 image(vec2 uv, float t) { return vec4(p1, uv.x, 0.0, 1.0); }".into()),
        );
        param(&mut g, s, "p1", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert!(e.error(s).is_none(), "{:?}", e.error(s));
        let img = e.read_rgba8(s).unwrap();
        // At the left edge uv.x is about 0 (pixel center): full red, almost no green.
        let c = img.get_pixel(0, 0).0;
        assert!(c[0] == 255 && c[1] < 8 && c[3] == 255, "{c:?}");
    }

    #[test]
    fn invalid_glsl_keeps_the_last_valid_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let s = add_node(&mut g, "texture.glsl");
        param(&mut g, s, "code", ParamValue::Text("vec4 image(vec2 uv, float t) { return vec4(0.0, 1.0, 0.0, 1.0); }".into()));
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert_eq!(e.read_rgba8(s).unwrap().get_pixel(1, 1).0, [0, 255, 0, 255]);

        // Code broken on the second line of the entered code.
        param(
            &mut g,
            s,
            "code",
            ParamValue::Text("vec4 image(vec2 uv, float t) {\n    return vec4(inconnue, 1.0, 1.0, 1.0);\n}".into()),
        );
        e.evaluate(g.graph(), 0.1, &[s]).expect("rendering does not stop");
        let msg = e.error(s).expect("error reported on the node").to_string();
        assert!(msg.contains("glsl:2:"), "line 2 expected : {msg}");
        assert!(msg.contains("inconnue"), "{msg}");
        assert_eq!(e.read_rgba8(s).unwrap().get_pixel(1, 1).0, [0, 255, 0, 255]);

        // Fix: the error disappears and the image changes.
        param(&mut g, s, "code", ParamValue::Text("vec4 image(vec2 uv, float t) { return vec4(1.0, 0.0, 0.0, 1.0); }".into()));
        e.evaluate(g.graph(), 0.2, &[s]).unwrap();
        assert!(e.error(s).is_none());
        assert_eq!(e.read_rgba8(s).unwrap().get_pixel(1, 1).0, [255, 0, 0, 255]);
    }

    #[test]
    fn glsl_columns_count_characters_not_bytes() {
        // The accented letter takes two bytes: the `=` is still the third character of its line.
        let source = "ok\né = 1";
        let equal = source.find('=').unwrap();
        assert_eq!(char_column(source, equal), 3);
        assert_eq!(char_column(source, 0), 1);
        assert_eq!(char_column(source, 3), 1);
    }
}
