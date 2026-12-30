//! Tests of the loop guard. No endless shader ever runs unprotected here: the endless codes go
//! through [`endless`], which checks on the CPU that every loop of the module got its exit
//! before anything reaches the GPU, and only the terminating shaders are compared with their
//! unprotected version.

use std::time::Instant;

use naga::valid::{Capabilities, ModuleInfo, ValidationFlags, Validator};
use projekt_graph::{Graph, History, NodeId, ParamValue};

use super::*;
use crate::bindings::{Binding, BindingKind};
use crate::fullscreen::{FullscreenPipeline, Uniforms, header};
use crate::pass_cache::SlotList;
use crate::tests::*;
use crate::ComputePipeline;

/// A ray marcher with everything that costs loops: distance field, soft shadows, ambient
/// occlusion, two reflections and a volume of fractal noise lit by a second march.
const RAY_MARCHER: &str = r#"
fn hash(p: vec3<f32>) -> f32 { let q = fract(p * 0.3183099 + 0.1) * 17.0; return fract(q.x * q.y * q.z * (q.x + q.y + q.z)); }
fn noise(x: vec3<f32>) -> f32 {
    let p = floor(x); var f = fract(x); f = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(hash(p), hash(p + vec3(1.0, 0.0, 0.0)), f.x), mix(hash(p + vec3(0.0, 1.0, 0.0)), hash(p + vec3(1.0, 1.0, 0.0)), f.x), f.y);
    let b = mix(mix(hash(p + vec3(0.0, 0.0, 1.0)), hash(p + vec3(1.0, 0.0, 1.0)), f.x), mix(hash(p + vec3(0.0, 1.0, 1.0)), hash(p + vec3(1.0)), f.x), f.y);
    return mix(a, b, f.z);
}
fn fbm(p_in: vec3<f32>) -> f32 {
    var p = p_in; var sum = 0.0; var a = 0.5;
    for (var i = 0; i < 5; i++) { sum += a * noise(p); p = p * 2.02 + 1.7; a *= 0.5; }
    return sum;
}
fn map(p: vec3<f32>) -> f32 {
    let q = vec3<f32>(fract(p.x * 0.5 + 0.5) * 2.0 - 1.0, p.y, fract(p.z * 0.5 + 0.5) * 2.0 - 1.0);
    let ball = length(q - vec3<f32>(0.0, 0.5, 0.0)) - 0.5;
    return min(ball, p.y);
}
fn normal(p: vec3<f32>) -> vec3<f32> {
    let e = vec2<f32>(0.001, 0.0);
    return normalize(vec3<f32>(map(p + e.xyy) - map(p - e.xyy), map(p + e.yxy) - map(p - e.yxy), map(p + e.yyx) - map(p - e.yyx)));
}
fn march(ro: vec3<f32>, rd: vec3<f32>) -> f32 {
    var d = 0.0;
    for (var i = 0; i < 160; i++) {
        let h = map(ro + rd * d);
        if h < 0.0005 * d { return d; }
        d += h;
        if d > 40.0 { break; }
    }
    return -1.0;
}
fn shadow(ro: vec3<f32>, rd: vec3<f32>) -> f32 {
    var res = 1.0; var d = 0.02; var i = 0;
    while i < 64 {
        i++;
        let h = map(ro + rd * d);
        res = min(res, 10.0 * h / d);
        d += clamp(h, 0.01, 0.3);
        if res < 0.005 || d > 8.0 { break; }
    }
    return clamp(res, 0.0, 1.0);
}
fn occlusion(p: vec3<f32>, n: vec3<f32>) -> f32 {
    var o = 0.0; var s = 1.0;
    for (var i = 0; i < 5; i++) { let h = 0.02 + 0.1 * f32(i); o += (h - map(p + n * h)) * s; s *= 0.8; }
    return clamp(1.0 - 1.5 * o, 0.0, 1.0);
}
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {
    let light = normalize(vec3<f32>(0.6, 0.7, -0.4));
    var ro = vec3<f32>(t, 1.4, -4.0);
    var rd = normalize(vec3<f32>((uv - 0.5) * vec2<f32>(1.78, -1.0), 1.1));
    let ro0 = ro; let rd0 = rd;
    var color = vec3<f32>(0.0); var weight = 1.0; var first = 40.0;
    for (var bounce = 0; bounce < 3; bounce++) {
        let d = march(ro, rd);
        if d < 0.0 { color += weight * mix(vec3<f32>(0.5, 0.7, 0.9), vec3<f32>(0.1, 0.2, 0.5), rd.y); break; }
        if bounce == 0 { first = d; }
        let p = ro + rd * d; let n = normal(p);
        let base = 0.5 + 0.5 * cos(vec3<f32>(0.0, 2.0, 4.0) + p.x + p.z * 0.5);
        color += weight * 0.7 * base * (max(dot(n, light), 0.0) * shadow(p + n * 0.002, light) + 0.2 * occlusion(p, n));
        weight *= 0.3; ro = p + n * 0.002; rd = reflect(rd, n);
    }
    var through = 1.0; var glow = vec3<f32>(0.0);
    for (var i = 0; i < 48; i++) {
        let d = f32(i) * 0.25;
        if d > first || through < 0.01 { break; }
        let p = ro0 + rd0 * d;
        let density = max(fbm(p * 1.3) - 0.55, 0.0) * 1.5;
        if density > 0.0 {
            var dark = 0.0;
            for (var j = 1; j <= 6; j++) { dark += max(fbm((p + light * 0.2 * f32(j)) * 1.3) - 0.55, 0.0); }
            glow += through * density * exp(-dark * 2.0) * 0.5;
            through *= exp(-density * 0.5);
        }
    }
    return vec4<f32>(color * through + glow, 1.0);
}
"#;

/// The same family in Shadertoy GLSL: rotating fractal, `for` with an early exit and `do while`.
const RAY_MARCHER_GLSL: &str = r#"
mat2 turn(float a) { float c = cos(a), s = sin(a); return mat2(c, -s, s, c); }
float map(vec3 p) {
    float scale = 1.0;
    for (int i = 0; i < 7; i++) {
        p = abs(p) - vec3(0.9, 0.7, 0.8);
        p.xy = turn(0.5 + iTime * 0.1) * p.xy;
        p.xz = turn(0.35) * p.xz;
        p *= 1.4; scale *= 1.4;
    }
    return (length(p) - 1.2) / scale;
}
void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    vec2 q = (fragCoord - 0.5 * iResolution.xy) / iResolution.y;
    vec3 ro = vec3(0.0, 0.0, -5.0), rd = normalize(vec3(q, 1.2));
    float d = 0.0; float steps = 0.0;
    for (int i = 0; i < 200; i++) {
        float h = map(ro + rd * d);
        if (h < 0.001 || d > 20.0) break;
        d += h * 0.7; steps += 1.0;
    }
    float glow = 0.0; int k = 0;
    do { glow += 0.01 / (0.01 + abs(map(ro + rd * d * float(k) / 16.0))); k++; } while (k < 16);
    fragColor = vec4(vec3(exp(-d * 0.2), steps / 200.0, glow * 0.1), 1.0);
}
"#;

fn validate(module: &Module) -> ModuleInfo {
    Validator::new(ValidationFlags::all(), Capabilities::all()).validate(module).expect("valid module")
}

/// The first statements of every loop, short ones included, are the check: emit,
/// `if { ... break; }`, store.
fn assert_every_loop_checked(module: &Module) {
    for f in module.functions.iter().map(|(_, f)| f).chain(module.entry_points.iter().map(|e| &e.function)) {
        walk(&f.body, &mut |s| {
            if let Statement::Loop { body, .. } = s {
                assert!(matches!(body[0], Statement::Emit(_)));
                let Statement::If { accept, .. } = &body[1] else { panic!("unprotected loop: {:?}", body[1]) };
                assert!(matches!(accept.last(), Some(Statement::Break)));
                assert!(matches!(body[2], Statement::Store { .. }));
            }
        });
    }
}

/// Protects `source` like the nodes do: the module and the number of loops that got an exit.
fn protected(source: &str) -> (Module, usize) {
    let mut module = parse(source).expect("valid source");
    let loops = protect(&mut module, Guard { report: true, ..Default::default() });
    validate(&module);
    (module, loops)
}

/// User code whose loops never end, checked before being given to a node.
fn endless(code: &str) -> ParamValue {
    let source = if code.contains("vec4 image") || code.contains("mainImage") {
        crate::operators::texture_glsl::translate(code).expect("valid GLSL")
    } else {
        // The prelude of the nodes, for the names the test codes use.
        format!("{code}\nstruct Surface {{ uv: vec2<f32> }};")
    };
    let (module, loops) = protected(&source);
    assert!(loops > 0, "the code has no loop");
    assert_every_loop_checked(&module);
    ParamValue::Text(code.into())
}

#[test]
fn every_loop_gets_an_exit() {
    let (module, loops) = protected(
        "fn deep(n: i32) -> f32 { var a = 0.0; loop { if n > 3 { while true { a += 1.0; } } switch n { case 1: { for (;;) { a += 1.0; } } case 2: { loop { a += 2.0; } } default: { loop { a += 3.0; } } } } return a; }
         @fragment fn fs(@location(0) x: f32) -> @location(0) vec4<f32> { var a = 0.0; loop { a += deep(i32(x)); continuing { break if a > 2.0; } } return vec4<f32>(a); }",
    );
    assert_eq!(loops, 6);
    assert_every_loop_checked(&module);
}

/// Loops with few iterations, known when compiling, are left to the driver.
#[test]
fn short_constant_loops_are_left_alone() {
    let checks = |body: &str| {
        let helpers = "const N = 8; const M: i32 = 8;
            fn eight(x: f32) -> f32 { var a = x; for (var i = 0; i < 8; i++) { a = fract(a * 2.0); } return a; }
            fn change(i: ptr<function, i32>) { *i = 0; }";
        protected(&format!("{helpers} @fragment fn fs(@location(0) x: f32) -> @location(0) vec4<f32> {{ var a = x; {body} return vec4<f32>(a); }}")).1
    };
    for short in [
        "for (var i = 0; i < 64; i++) { a += 1.0; }",
        "for (var i = 1u; i <= 64u; i += 1u) { a += 1.0; }",
        "for (var i = 0; i < N; i++) { if a > 2.0 { continue; } if a > 1.0 { break; } a += 1.0; }",
        "for (var i = 0; i < M; i++) { for (var j = 0; j < 4; j++) { a += f32(i * j); } }",
        "for (var i = 0; i < 7; i++) { a = eight(a); }",
        "for (var i = -640; i < 0; i += 10) { a += 1.0; }",
    ] {
        assert_eq!(checks(short), 0, "{short}");
    }
    // Too long, or not proven to end: always checked.
    for (loops, code) in [
        (1, "for (var i = 0; i < 65; i++) { a += 1.0; }"),
        (1, "for (var i = 0; i < 8; i++) { a = eight(eight(a)); }"),
        (1, "for (var i = 0; i < 9; i++) { for (var j = 0; j < 8; j++) { a += 1.0; } }"),
        (1, "for (var i = 0; i < 8; i++) { i = 0; }"),
        (1, "for (var i = 0; i < 8; i++) { if a > 0.5 { i -= 1; } }"),
        (1, "for (var i = 0; i < 8; i++) { let p = &i; *p = 0; }"),
        (1, "for (var i = 0; i < 8; i++) { change(&i); }"),
        (1, "for (var i = 0; i < 8; i += 0) { a += 1.0; }"),
        (1, "for (var i = 0; i < 8; i -= 1) { a += 1.0; }"),
        (1, "for (var i = 0; i < 8; i += i32(x)) { a += 1.0; }"),
        (1, "for (var i = i32(x); i < 8; i++) { a += 1.0; }"),
        (1, "for (var i = 0; i < i32(x); i++) { a += 1.0; }"),
        (1, "for (var i = 0; i != 9; i += 2) { a += 1.0; }"),
        (1, "for (var i = 2147483640; i <= 2147483647; i++) { a += 1.0; }"),
        (1, "for (var i = 4294967290u; i <= 4294967295u; i++) { a += 1.0; }"),
        (1, "for (var f = 100000000.0; f < 100000010.0; f += 1.0) { a += 1.0; }"),
        (1, "for (var i = 0; i < 8; ) { a += 1.0; }"),
        (1, "for (var i = 0; ; i++) { a += 1.0; }"),
        // The test or the step uses a value read before the loop.
        (1, "var i = 0; let j = i; loop { if j < 8 {} else { break; } continuing { i = i + 1; } }"),
        (1, "var i = 0; let j = i; loop { if i < 8 {} else { break; } continuing { i = j + 1; } }"),
        // The variable starts from what a previous loop or branch left.
        (1, "var i = 0; if x > 0.5 { i = -2000000000; } loop { if i < 8 {} else { break; } continuing { i = i + 1; } }"),
        // Reached again by the outer loop, with a variable declared outside.
        (2, "var i = 0; loop { loop { if i < 8 {} else { break; } continuing { i = i + 1; } } i = i32(a); }"),
    ] {
        assert_eq!(checks(code), loops, "{code}");
    }
}

#[test]
fn a_module_without_loop_is_unchanged() {
    let source = "@fragment fn fs() -> @location(0) vec4<f32> { return vec4<f32>(1.0); }";
    let mut module = parse(source).unwrap();
    assert_eq!(protect(&mut module, Guard { report: true, ..Default::default() }), 0);
    assert_eq!(format!("{module:?}"), format!("{:?}", parse(source).unwrap()));
}

/// The exit depends on data, yet the reads with implicit derivatives in and after the loop stay
/// valid, and so do those of a called function.
#[test]
fn implicit_derivatives_in_and_after_a_loop_stay_valid() {
    let source = "@group(0) @binding(0) var t: texture_2d<f32>; @group(0) @binding(1) var s: sampler;
        fn read(uv: vec2<f32>) -> vec4<f32> { var c = vec4<f32>(0.0); for (var i = 0; i < 400; i++) { c += textureSample(t, s, uv * f32(i)); } return c + dpdx(c); }
        @fragment fn fs(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
            var c = vec4<f32>(0.0);
            for (var i = 0; i < 400; i++) { c += read(uv); c += textureSample(t, s, uv); }
            return c + textureSample(t, s, uv);
        }";
    validate(&parse(source).unwrap());
    assert_eq!(protected(source).1, 2);
}

/// Only the functions declared in the user code are changed when its length is given.
#[test]
fn the_loops_of_the_engine_are_left_alone() {
    let user = "fn a() { loop { break; } }";
    let source = format!("{user}\nfn b() {{ loop {{ break; }} }}\n@fragment fn fs() {{ loop {{ break; }} a(); b(); }}");
    let mut module = parse(&source).unwrap();
    assert_eq!(protect(&mut module, Guard { user_code: Some(user.len()), ..Default::default() }), 1);
    validate(&module);
}

/// Loops with a barrier have a counter of their own, the same for the whole workgroup.
#[test]
fn a_loop_with_a_barrier_has_its_own_counter() {
    let (module, loops) = protected(
        "fn wait() { workgroupBarrier(); }
         @compute @workgroup_size(4) fn main(@builtin(local_invocation_index) i: u32) { for (var k = 0u; k < i; k++) {} loop { wait(); } }",
    );
    assert_eq!(loops, 2);
    let main = &module.entry_points[0].function;
    let mut counters = Vec::new();
    walk(&main.body, &mut |s| {
        if let Statement::Loop { body, .. } = s
            && let Statement::Store { pointer, .. } = body[2]
            && let Expression::GlobalVariable(g) = main.expressions[pointer]
        {
            counters.push(module.global_variables[g].name.clone().unwrap());
        }
    });
    assert_eq!(counters, ["projekt_loop_iterations", "projekt_barrier_loop_iterations"]);
}

/// Evaluates `node` until its overrun flag is read back, then returns a pixel.
fn settle(e: &mut TestEngine, g: &History, node: NodeId) -> [u8; 4] {
    for _ in 0..2 {
        e.evaluate(g.graph(), 0.0, &[node]).unwrap();
        e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }
    assert_eq!(e.error(node), None);
    e.read_rgba8(node).unwrap().get_pixel(5, 5).0
}

fn warned(e: &TestEngine, node: NodeId) -> bool {
    e.warning(node).is_some_and(|w| w.contains(&LOOP_BUDGET.to_string()))
}

/// Endless loops are cut, the image is displayed, and the warning goes away with the fix.
#[test]
fn endless_loops_render_and_warn() {
    let Some(mut e) = engine() else { return };
    let green = "return vec4<f32>(0.0, 1.0, select(0.0, 1.0, a < 0.0), 1.0);";
    let wgsl = [
        format!("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {{ var a = 0.0; loop {{ a += 1.0; }} {green} }}"),
        format!("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {{ var a = 0.0; while (true) {{ a += uv.x; }} {green} }}"),
        // Nested loops: without a shared counter this one would run budget squared iterations.
        format!("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {{ var a = 0.0; loop {{ loop {{ a += 1.0; }} }} {green} }}"),
        // Bounded loops whose product is far beyond the budget, through a called function.
        format!(
            "fn slow(x: f32) -> f32 {{ var a = x; for (var i = 0; i < 30000; i++) {{ a = fract(a + 0.1); }} return a; }}
             fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {{ var a = 0.0; for (var i = 0; i < 30000; i++) {{ a = slow(a); }} {green} }}"
        ),
    ];
    let glsl = [
        "vec4 image(vec2 uv, float t) { float a = 0.0; while (true) { a += uv.x; } return vec4(0.0, 1.0, a < 0.0 ? 1.0 : 0.0, 1.0); }",
        "vec4 image(vec2 uv, float t) { float a = 0.0; for (;;) { a += 1.0; } return vec4(0.0, 1.0, a < 0.0 ? 1.0 : 0.0, 1.0); }",
        "void mainImage(out vec4 o, in vec2 p) { float a = 0.0; do { a += 1.0; } while (true); o = vec4(0.0, 1.0, a < 0.0 ? 1.0 : 0.0, 1.0); }",
    ];
    let mut g = History::new(Graph::new());
    let shader = add_node(&mut g, "texture.shader");
    let translated = add_node(&mut g, "texture.glsl");
    let cases = wgsl.iter().map(|c| (shader, c.as_str())).chain(glsl.iter().map(|c| (translated, *c)));
    for (node, code) in cases {
        param(&mut g, node, "code", endless(code));
        assert_eq!(settle(&mut e, &g, node), [0, 255, 0, 255], "{code}");
        assert!(warned(&e, node), "no warning: {code}");
    }
    let fixed = "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { var a = 0.0; for (var i = 0; i < 100; i++) { a += 0.01; } return vec4<f32>(a); }";
    assert_eq!(protected(fixed).1, 1);
    param(&mut g, shader, "code", ParamValue::Text(fixed.into()));
    settle(&mut e, &g, shader);
    assert_eq!(e.warning(shader), None);
}

/// An endless loop in a material, with and without a displaced surface.
#[test]
fn an_endless_material_renders() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let sphere = add_node(&mut g, "geometry.sphere");
    let m = add_node(&mut g, "geometry.shader_material");
    let r = add_node(&mut g, "texture.render3d");
    link(&mut g, sphere, m, "geometry");
    link(&mut g, m, r, "object1");
    param(&mut g, r, "default_lighting", ParamValue::Bool(false));
    param(&mut g, r, "halo", ParamValue::Float(0.0));
    let code = "fn material(s: Surface) -> vec4<f32> { var a = 0.0; loop { a += s.uv.x; } emissive = vec3<f32>(0.0, 1.0, 0.0); return vec4<f32>(a * 0.0); }";
    // `emissive` belongs to the engine part of the module: the check uses a stand-in.
    endless(&code.replace("emissive =", "let e ="));
    param(&mut g, m, "code", ParamValue::Text(code.into()));
    for displaced in [false, true] {
        if displaced {
            let white = add_node(&mut g, "texture.color");
            link(&mut g, white, m, "displacement");
            param(&mut g, m, "displacement", ParamValue::Float(0.1));
        }
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!((e.error(m), e.error(r)), (None, None));
        let p = e.read_rgba8(r).unwrap().get_pixel(32, 18).0;
        assert!(p[1] == 255, "displaced {displaced}: {p:?}");
    }
}

/// An endless compute shader ends, writes its result and warns, even when its threads wait for
/// each other after having used different numbers of iterations.
#[test]
fn an_endless_compute_ends() {
    let Some(e) = engine() else { return };
    let (device, queue) = (e.device(), e.queue());
    let source = "@group(0) @binding(0) var<storage, read_write> output: array<u32>;
        @compute @workgroup_size(16) fn main(@builtin(local_invocation_index) i: u32) {
            var a = 0u;
            for (var k = 0u; k < i * 100u; k++) { a += k; }
            loop { workgroupBarrier(); a += 1u; }
            loop { a += 1u; }
            output[i] = select(7u, 8u, a == 0u);
        }";
    assert_eq!(protected(source).1, 3);
    let pipeline = ComputePipeline::compile_guarded(device, "test.endless", source, "main", &[BindingKind::Storage { read_only: false }]).unwrap();
    let buffer = |usage| device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 64, usage, mapped_at_creation: false });
    let output = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let readback = buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
    let mut encoder = device.create_command_encoder(&Default::default());
    pipeline.execute(device, &mut encoder, &[Binding::Storage(&output)], [1, 1, 1]);
    encoder.copy_buffer_to_buffer(&output, 0, &readback, 0, 64);
    queue.submit(Some(encoder.finish()));
    readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    assert_eq!(bytemuck::cast_slice::<u8, u32>(&readback.slice(..).get_mapped_range().unwrap()), [7; 16]);
    assert!(pipeline.loop_warning().is_some());
}

/// Errors are those of the entered code, even with loops before them.
#[test]
fn errors_keep_the_lines_of_the_entered_code() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let shader = add_node(&mut g, "texture.shader");
    let glsl = add_node(&mut g, "texture.glsl");
    let text = |s: &str| ParamValue::Text(s.into());
    param(&mut g, shader, "code", text("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {\n    loop { }\n    return unknown;\n}"));
    param(&mut g, glsl, "code", text("vec4 image(vec2 uv, float t) {\n    while (true) { }\n    return vec4(unknown);\n}"));
    e.evaluate(g.graph(), 0.0, &[shader, glsl]).unwrap();
    assert!(e.error(shader).is_some_and(|m| m.contains("wgsl:3:") && m.contains("unknown")), "{:?}", e.error(shader));
    assert!(e.error(glsl).is_some_and(|m| m.contains("glsl:3:") && m.contains("unknown")), "{:?}", e.error(glsl));
    // Parsing or validation: the message is the one of the compilation without protection.
    for body in ["loop { }\n    return unknown;", "loop { }\n    return uv;", "for (;;) { a = 1.0 }\n    return uv.xyxy;"] {
        let tail = "@fragment fn fs(in: VertexOutput) -> @location(0) vec4<f32> { return image(in.uv); }";
        let source = format!("fn image(uv: vec2<f32>) -> vec4<f32> {{\n    {body}\n}}\n{}{tail}", header(&[]));
        let expected = FullscreenPipeline::compile(e.device(), "test.error", &source, 0, FORMAT).err().expect("invalid code");
        let message = FullscreenPipeline::compile_guarded(e.device(), "test.error", &source, 0, FORMAT).err();
        assert_eq!(message, Some(expected));
    }
}

/// A terminating shader of the comparisons: complete WGSL module and its fragment entry point.
struct Sample {
    name: &'static str,
    source: String,
    entry: &'static str,
    p: [f32; 4],
}

fn samples() -> Vec<Sample> {
    let glsl = |code: &str| crate::operators::texture_glsl::translate(code).unwrap();
    let pendulums = Graph::from_json(include_str!("../../../tests/fixtures/pendules-ableton.projekt")).unwrap();
    let pendulums = pendulums.nodes().find(|n| n.kind == "texture.glsl").and_then(|n| n.params.get("code")).unwrap();
    let ParamValue::Text(pendulums) = pendulums else { panic!("the code is a text") };
    let tail = "@fragment fn fs(in: VertexOutput) -> @location(0) vec4<f32> { return image(in.uv, u.q.x); }";
    vec![
        Sample { name: "ray marcher WGSL", source: format!("{RAY_MARCHER}{}{tail}", header(&["a", "b", "c", "d"])), entry: "fs", p: [0.0; 4] },
        Sample { name: "ray marcher GLSL", source: glsl(RAY_MARCHER_GLSL), entry: "main", p: [0.0; 4] },
        Sample { name: "pendules-ableton", source: glsl(pendulums), entry: "main", p: [100.0, 0.5, 0.3, 0.4] },
    ]
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Draws a sample outside a graph, to compare its protected and unprotected versions.
struct Bench<'a> {
    e: &'a TestEngine,
    size: (u32, u32),
    target: wgpu::Texture,
    empty: wgpu::TextureView,
    sampler: wgpu::Sampler,
    slots: SlotList,
}

impl<'a> Bench<'a> {
    fn new(e: &'a TestEngine, size: (u32, u32)) -> Self {
        let texture = |(width, height), usage| {
            e.device().create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage,
                view_formats: &[],
            })
        };
        Self {
            e,
            size,
            target: texture(size, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC),
            empty: texture((1, 1), wgpu::TextureUsages::TEXTURE_BINDING).create_view(&Default::default()),
            sampler: e.device().create_sampler(&Default::default()),
            slots: Default::default(),
        }
    }

    /// `budget`: `None` for the unprotected version (terminating shaders only).
    fn compile(&self, s: &Sample, budget: Option<u32>) -> FullscreenPipeline {
        let d = self.e.device();
        let vertex = header(&["a", "b", "c", "d"]);
        match budget {
            Some(b) => FullscreenPipeline::compile_with_budget(d, s.name, &vertex, &s.source, s.entry, 4, FORMAT, b),
            None => FullscreenPipeline::compile_unprotected(d, s.name, &vertex, &s.source, s.entry, 4, FORMAT),
        }
        .unwrap()
    }

    /// Draws `count` times and returns the milliseconds per draw, GPU wait included.
    fn draw(&mut self, pipeline: &FullscreenPipeline, p: [f32; 4], count: u32) -> f64 {
        let view = self.target.create_view(&Default::default());
        let u = Uniforms { p, globals: [1.5, self.size.0 as f32, self.size.1 as f32, 0.0], q: [1.5, 0.0, 0.0, 0.0], ..Default::default() };
        let mut encoder = self.e.device().create_command_encoder(&Default::default());
        self.slots.restart();
        for _ in 0..count {
            pipeline.draw(self.e.device(), self.e.queue(), &mut encoder, &mut self.slots, &self.sampler, &view, &u, &[&self.empty; 4]);
        }
        let start = Instant::now();
        self.e.queue().submit(Some(encoder.finish()));
        self.e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
        start.elapsed().as_secs_f64() * 1000.0 / f64::from(count)
    }

    /// Raw half floats of the target.
    fn pixels(&self) -> Vec<u8> {
        let (width, height) = self.size;
        let row = (width * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.e.device().create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.e.device().create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) },
            },
            self.target.size(),
        );
        self.e.queue().submit(Some(encoder.finish()));
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = buffer.slice(..).get_mapped_range().unwrap();
        (0..height).flat_map(|y| data[(y * row) as usize..][..(width * 8) as usize].to_vec()).collect()
    }
}

/// The protected version of a terminating shader gives the same image, to the bit.
#[test]
fn ray_marchers_render_the_same_image() {
    let Some(e) = engine() else { return };
    let mut bench = Bench::new(&e, (320, 180));
    for s in samples() {
        let (plain, guarded) = (bench.compile(&s, None), bench.compile(&s, Some(LOOP_BUDGET)));
        bench.draw(&plain, s.p, 1);
        let expected = bench.pixels();
        assert!(expected.chunks(8).any(|c| c != &expected[..8]), "{}: uniform image", s.name);
        bench.draw(&guarded, s.p, 1);
        let differences = bench.pixels().chunks(8).zip(expected.chunks(8)).filter(|(a, b)| a != b).count();
        assert_eq!(differences, 0, "{}: pixels that differ", s.name);
        assert_eq!(guarded.loop_warning(), None, "{}", s.name);
    }
}

/// Figures of `docs/dev/performance.md`. On an idle machine:
/// `cargo test --release -p projekt-engine --lib measure_the_loop_guard -- --ignored --nocapture`
#[test]
#[ignore = "measurement, to run alone"]
fn measure_the_loop_guard() {
    let Some(e) = exclusive_engine() else { return };
    let mut bench = Bench::new(&e, (1920, 1080));
    for s in samples() {
        let (plain, guarded) = (bench.compile(&s, None), bench.compile(&s, Some(LOOP_BUDGET)));
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for _ in 0..30 {
            a.push(bench.draw(&plain, s.p, 10));
            b.push(bench.draw(&guarded, s.p, 10));
        }
        a.sort_by(f64::total_cmp);
        b.sort_by(f64::total_cmp);
        let (a, b) = (a[a.len() / 2], b[b.len() / 2]);
        // Smallest budget that no pixel exceeds: the iterations of the most expensive pixel.
        let (mut low, mut high) = (0, LOOP_BUDGET);
        while high - low > 1 {
            let middle = (low + high) / 2;
            let p = bench.compile(&s, Some(middle));
            bench.draw(&p, s.p, 1);
            if p.loop_warning().is_some() { low = middle } else { high = middle }
        }
        println!("{}: {a:.3} ms, protected {b:.3} ms ({:+.1} %), at most {high} counted iterations per pixel", s.name, (b / a - 1.0) * 100.0);
    }
    // Cost of an endless loop once cut, growing sizes: stops before a frame gets too long.
    let source = format!(
        "fn image(uv: vec2<f32>) -> vec4<f32> {{ var a = uv.x; loop {{ a = sin(a * 1.0001 + uv.y) + cos(a); }} return vec4<f32>(a); }}
         {}@fragment fn fs(in: VertexOutput) -> @location(0) vec4<f32> {{ return image(in.uv); }}",
        header(&["a", "b", "c", "d"])
    );
    assert_eq!(protected(&source).1, 1);
    let s = Sample { name: "endless", source, entry: "fs", p: [0.0; 4] };
    for size in [(240, 135), (480, 270), (960, 540), (1920, 1080)] {
        let mut bench = Bench::new(&e, size);
        let p = bench.compile(&s, Some(LOOP_BUDGET));
        let ms = bench.draw(&p, s.p, 1);
        println!("endless loop at {}x{}: {ms:.1} ms", size.0, size.1);
        if ms > 200.0 {
            break;
        }
    }
}
