use projekt_graph::{Command, Graph, History, NodeId, ParamValue};

use crate::Engine;

// Shared helpers: the tests of an operator, written in its own file of
// `src/operators/`, import them with `use crate::tests::*;`.

/// Headless engine. Without a GPU adapter, the test fails, unless the skip variable (see the README) is 1
/// (machine without a GPU): the test is then explicitly skipped (`None`).
///
/// The engine holds a shared slot of the GPU gate for its whole life: at most
/// [`MAX_SHARED_ENGINES`] tests use the GPU together, and never while a GPU budget test runs
/// (see [`exclusive_engine`]).
pub(crate) fn engine() -> Option<TestEngine> {
    new_engine(GpuSlot::shared())
}

/// Engine for a GPU budget test (cost read through the GPU timestamps). The GPU runs the
/// contexts of concurrent tests by time slices, and a timestamp pair spans the slices given to
/// the other contexts: a pass that takes 3 ms then reads about 32 ms. This engine waits until no
/// other test engine is alive and keeps new ones out until it is dropped, so the measurement
/// is the cost of the node alone.
pub(crate) fn exclusive_engine() -> Option<TestEngine> {
    new_engine(GpuSlot::exclusive())
}

fn new_engine(slot: GpuSlot) -> Option<TestEngine> {
    match Engine::new_headless() {
        Ok(mut e) => {
            e.set_resolution(64, 36);
            Some(TestEngine { engine: e, _slot: slot })
        }
        Err(err) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => {
            eprintln!("test skipped (PROJEKT_NO_GPU=1): {err}");
            None
        }
        Err(err) => panic!("no GPU adapter ({err}); set PROJEKT_NO_GPU=1 to skip these tests"),
    }
}

/// Engine of a test, with its slot of the GPU gate (released after the engine is dropped).
pub(crate) struct TestEngine {
    engine: Engine,
    _slot: GpuSlot,
}

impl std::ops::Deref for TestEngine {
    type Target = Engine;
    fn deref(&self) -> &Engine {
        &self.engine
    }
}

impl std::ops::DerefMut for TestEngine {
    fn deref_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }
}

/// State of the GPU gate: engines alive in shared slots, and whether a budget test holds (or is
/// waiting for) the GPU alone.
/// Most test engines alive at once. Every engine is a GPU device of its own (about 130 MB of
/// video memory once it has rendered): with one test per core, a few tens of devices fill the
/// memory of a laptop GPU shared with other processes, and the next device creation fails
/// ("Not enough memory left", "Parent device is lost").
const MAX_SHARED_ENGINES: usize = 12;

struct Gate {
    shared: usize,
    exclusive: bool,
}

static GATE: std::sync::Mutex<Gate> = std::sync::Mutex::new(Gate { shared: 0, exclusive: false });
static GATE_CHANGED: std::sync::Condvar = std::sync::Condvar::new();

thread_local! {
    /// Shared slots held by this thread: a test that already has an engine may open another
    /// one even while a budget test waits (otherwise both would wait for each other).
    static HELD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn gate() -> std::sync::MutexGuard<'static, Gate> {
    GATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn wait(g: std::sync::MutexGuard<'static, Gate>) -> std::sync::MutexGuard<'static, Gate> {
    GATE_CHANGED.wait(g).unwrap_or_else(std::sync::PoisonError::into_inner)
}

enum GpuSlot {
    Shared,
    Exclusive,
}

impl GpuSlot {
    fn shared() -> Self {
        let mut g = gate();
        // A thread that already holds a slot never waits (it would wait for itself).
        if HELD.get() == 0 {
            while g.exclusive || g.shared >= MAX_SHARED_ENGINES {
                g = wait(g);
            }
        }
        g.shared += 1;
        HELD.set(HELD.get() + 1);
        GpuSlot::Shared
    }

    fn exclusive() -> Self {
        assert_eq!(HELD.get(), 0, "a GPU budget test must not hold another test engine");
        let mut g = gate();
        while g.exclusive {
            g = wait(g);
        }
        // Taken at once so that no new engine starts, then wait for the running ones to end.
        g.exclusive = true;
        while g.shared > 0 {
            g = wait(g);
        }
        GpuSlot::Exclusive
    }
}

impl Drop for GpuSlot {
    fn drop(&mut self) {
        let mut g = gate();
        match self {
            GpuSlot::Shared => {
                g.shared -= 1;
                HELD.set(HELD.get().saturating_sub(1));
            }
            GpuSlot::Exclusive => g.exclusive = false,
        }
        drop(g);
        GATE_CHANGED.notify_all();
    }
}

pub(crate) fn add_node(g: &mut History, kind: &str) -> NodeId {
    g.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap()
}

pub(crate) fn param(g: &mut History, node: NodeId, p: &str, v: ParamValue) {
    g.apply(Command::SetParam { node, param: p.into(), value: v }).unwrap();
}

pub(crate) fn link(g: &mut History, from: NodeId, to: NodeId, port: &str) {
    g.apply(Command::Connect { from: (from, "output".into()), to: (to, port.into()) }).unwrap();
}

pub(crate) fn unlink(g: &mut History, from: NodeId, to: NodeId, port: &str) {
    g.apply(Command::Disconnect { from: (from, "output".into()), to: (to, port.into()) }).unwrap();
}

pub(crate) fn approx_eq(a: u8, b: u8) -> bool {
    a.abs_diff(b) <= 1
}

#[test]
fn constant_color_pixel_exact() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let c = add_node(&mut g, "texture.color");
    param(&mut g, c, "color", ParamValue::Color([1.0, 0.0, 0.2, 1.0]));
    e.evaluate(g.graph(), 0.0, &[c]).unwrap();
    let img = e.read_rgba8(c).unwrap();
    assert_eq!(img.dimensions(), (64, 36));
    for p in img.pixels() {
        assert_eq!(p.0, [255, 0, 51, 255]);
    }
}

#[test]
fn noise_varies_across_the_image() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let n = add_node(&mut g, "texture.noise");
    e.evaluate(g.graph(), 0.0, &[n]).unwrap();
    let img = e.read_rgba8(n).unwrap();
    let first = img.get_pixel(0, 0).0[0];
    assert!(img.pixels().any(|p| p.0[0].abs_diff(first) > 8), "uniform noise");
    assert!(img.pixels().all(|p| p.0[3] == 255 && p.0[0] == p.0[1]));
}

#[test]
fn valid_shader() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let s = add_node(&mut g, "texture.shader");
    param(
        &mut g,
        s,
        "code",
        ParamValue::Text("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(p1, 0.0, 1.0, 1.0); }".into()),
    );
    param(&mut g, s, "p1", ParamValue::Float(1.0));
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert!(e.error(s).is_none());
    let img = e.read_rgba8(s).unwrap();
    assert_eq!(img.get_pixel(3, 3).0, [255, 0, 255, 255]);
}

#[test]
fn invalid_shader_keeps_last_valid_image() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let s = add_node(&mut g, "texture.shader");
    param(
        &mut g,
        s,
        "code",
        ParamValue::Text("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(0.0, 1.0, 0.0, 1.0); }".into()),
    );
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(1, 1).0, [0, 255, 0, 255]);

    // Code broken on the second line.
    param(
        &mut g,
        s,
        "code",
        ParamValue::Text("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {\n    return vec4<f32>(unknown_name, 1.0);\n}".into()),
    );
    e.evaluate(g.graph(), 0.1, &[s]).expect("rendering does not stop");
    let msg = e.error(s).expect("error reported on the node").to_string();
    eprintln!("message: {msg}");
    assert!(msg.contains("unknown_name"), "{msg}");
    assert!(msg.contains("wgsl:2:"), "line 2 expected: {msg}");
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(1, 1).0, [0, 255, 0, 255]);

    // Fix: the error disappears and the image changes.
    param(
        &mut g,
        s,
        "code",
        ParamValue::Text("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(0.0, 0.0, 1.0, 1.0); }".into()),
    );
    e.evaluate(g.graph(), 0.2, &[s]).unwrap();
    assert!(e.error(s).is_none());
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(1, 1).0, [0, 0, 255, 255]);
}

#[test]
fn unchanged_node_not_recomputed_and_textures_reused() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let c = add_node(&mut g, "texture.color");
    let n = add_node(&mut g, "texture.noise");
    param(&mut g, n, "speed", ParamValue::Float(1.0));
    let m = add_node(&mut g, "texture.mix");
    link(&mut g, c, m, "a");
    link(&mut g, n, m, "b");
    let r1 = e.evaluate(g.graph(), 0.0, &[m]).unwrap();
    assert_eq!(r1.recomputed.len(), 3);
    // Time changes: only the noise (time-dependent) and its dependent are recomputed.
    let r2 = e.evaluate(g.graph(), 1.0, &[m]).unwrap();
    assert_eq!(r2.reused, vec![c]);
    assert_eq!(r2.recomputed, vec![n, m]);
    assert!(e.compute_time(n).is_some());
    // Nothing changes: everything is reused.
    let r3 = e.evaluate(g.graph(), 1.0, &[m]).unwrap();
    assert!(r3.recomputed.is_empty());
    // Color change: it and the mix.
    param(&mut g, c, "color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
    let r4 = e.evaluate(g.graph(), 1.0, &[m]).unwrap();
    assert_eq!(r4.recomputed, vec![c, m]);
    // No extra allocation, and recycling of a removed node.
    assert_eq!(e.created_textures(), 3);
    g.apply(Command::RemoveNode { node: m }).unwrap();
    e.evaluate(g.graph(), 1.0, &[c]).unwrap();
    assert_eq!(e.free_textures(), 1);
    let c2 = add_node(&mut g, "texture.color");
    e.evaluate(g.graph(), 1.0, &[c2]).unwrap();
    assert_eq!(e.created_textures(), 3);
}

#[test]
fn dt_specific_to_each_time_dependent_node() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    // `a` is evaluated every frame (output), `b` every other frame (animated preview).
    let a = add_node(&mut g, "texture.noise");
    let b = add_node(&mut g, "texture.noise");
    param(&mut g, a, "speed", ParamValue::Float(1.0));
    param(&mut g, b, "speed", ParamValue::Float(1.0));
    let frame_dt = 1.0 / 60.0;
    for i in 0..=6 {
        let t = i as f32 * frame_dt;
        e.evaluate(g.graph(), t, &[a]).unwrap();
        if i % 2 == 0 {
            e.evaluate(g.graph(), t, &[b]).unwrap();
        }
        if i > 0 {
            assert!((e.dt(a).unwrap() - frame_dt).abs() < 1e-5, "dt of a: {:?}", e.dt(a));
        }
        if i > 0 && i % 2 == 0 {
            assert!((e.dt(b).unwrap() - 2.0 * frame_dt).abs() < 1e-5, "dt of b: {:?}", e.dt(b));
        }
    }
    // First computation: zero time step.
    let c = add_node(&mut g, "texture.noise");
    param(&mut g, c, "speed", ParamValue::Float(1.0));
    e.evaluate(g.graph(), 1.0, &[c]).unwrap();
    assert_eq!(e.dt(c), Some(0.0));
}

#[test]
fn fully_reused_frame_without_submission() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let c = add_node(&mut g, "texture.color");
    e.evaluate(g.graph(), 0.0, &[c]).unwrap();
    // Nothing to recompute: the evaluation does nothing and the result stays readable.
    let r = e.evaluate(g.graph(), 0.0, &[c]).unwrap();
    assert!(r.recomputed.is_empty());
    assert_eq!(e.read_rgba8(c).unwrap().dimensions(), (64, 36));
}

#[test]
fn lfo_evaluated() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let l = add_node(&mut g, "value.lfo");
    e.evaluate(g.graph(), 0.25, &[l]).unwrap();
    assert!((e.value(l).unwrap() - 1.0).abs() < 1e-5);
}

#[test]
fn unconnected_required_input_reported_at_evaluation() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let a = add_node(&mut g, "texture.color");
    param(&mut g, a, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
    let m = add_node(&mut g, "texture.mix");
    let s = add_node(&mut g, "output.screen");
    // Editing accepts the incomplete graph; evaluation reports the error on the nodes.
    e.evaluate(g.graph(), 0.0, &[m, s]).unwrap();
    assert_eq!(e.error(m), Some("entrées non reliées : a, b"));
    assert_eq!(e.error(s), Some("entrée non reliée : input"));
    assert!(e.texture(s).is_none());
    link(&mut g, a, m, "a");
    e.evaluate(g.graph(), 0.0, &[m]).unwrap();
    assert_eq!(e.error(m), Some("entrée non reliée : b"));
    link(&mut g, a, m, "b");
    link(&mut g, m, s, "input");
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert!(e.error(m).is_none());
    assert!(e.error(s).is_none());
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(0, 0).0, [255, 0, 0, 255]);
    // Unlinked: error reported, but the output keeps its last source (no black).
    unlink(&mut g, m, s, "input");
    e.evaluate(g.graph(), 0.1, &[s]).unwrap();
    assert_eq!(e.error(s), Some("entrée non reliée : input"));
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(0, 0).0, [255, 0, 0, 255]);
    // The shader has optional inputs: no error without a link.
    let sh = add_node(&mut g, "texture.shader");
    e.evaluate(g.graph(), 0.0, &[sh]).unwrap();
    assert!(e.error(sh).is_none());
}

#[test]
fn every_registry_node_has_an_operator_and_vice_versa() {
    use std::collections::BTreeSet;
    // Structural nodes (components and their ports) are never evaluated.
    let kinds: BTreeSet<&str> = projekt_graph::registry().list().filter(|k| !k.structural).map(|k| k.id.as_str()).collect();
    let mut ops = BTreeSet::new();
    for f in crate::factories() {
        assert!(ops.insert(f.kind), "operator \"{}\" declared twice", f.kind);
    }
    let without_operator: Vec<_> = kinds.difference(&ops).collect();
    let without_definition: Vec<_> = ops.difference(&kinds).collect();
    assert!(without_operator.is_empty(), "nodes without operator: {without_operator:?}");
    assert!(without_definition.is_empty(), "operators without definition: {without_definition:?}");
    for k in ["texture.color", "texture.noise", "texture.shader", "texture.mix", "output.screen", "value.lfo"] {
        assert!(ops.contains(k), "{k}");
    }
}

/// Estimated GPU memory of a node (see [`Engine::gpu_memory`]), 0 if it holds none.
pub(crate) fn node_gpu_bytes(e: &Engine, node: NodeId) -> u64 {
    e.gpu_memory().nodes.iter().find(|m| m.node == node).map_or(0, |m| m.bytes)
}

pub(crate) fn int(g: &mut History, node: NodeId, p: &str, v: i32) {
    param(g, node, p, ParamValue::Int(v));
}

#[test]
fn per_node_resolution_inherited_fixed_or_project() {
    use projekt_graph::resolution::*;
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let a = add_node(&mut g, "texture.color");
    param(&mut g, a, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
    let b = add_node(&mut g, "texture.color");
    param(&mut g, b, "color", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
    let m = add_node(&mut g, "texture.mix");
    let s = add_node(&mut g, "output.screen");
    link(&mut g, a, m, "a");
    link(&mut g, b, m, "b");
    link(&mut g, m, s, "input");
    // By default: everything at the project resolution (forced to 64x36 by the test engine).
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert_eq!(e.size(m), Some((64, 36)));
    assert_eq!(e.format(m), Some(TextureFormat::Rgba16Float));
    // a fixed at 16x8: the mix inherits from its first input, the output follows.
    int(&mut g, a, PARAM_RESOLUTION, ResolutionMode::Fixed as i32);
    int(&mut g, a, PARAM_WIDTH, 16);
    int(&mut g, a, PARAM_HEIGHT, 8);
    let r = e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert_eq!(r.recomputed, vec![a, m, s]);
    assert_eq!(e.size(a), Some((16, 8)));
    assert_eq!(e.size(b), Some((64, 36)));
    assert_eq!(e.size(m), Some((16, 8)));
    let img = e.read_rgba8(s).unwrap();
    assert_eq!(img.dimensions(), (16, 8));
    let p = img.get_pixel(3, 3).0;
    assert!(approx_eq(p[0], 128) && approx_eq(p[2], 128), "{p:?}");
    // The mix in project mode: project resolution, whatever the input.
    int(&mut g, m, PARAM_RESOLUTION, ResolutionMode::Project as i32);
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert_eq!(e.size(m), Some((64, 36)));
    // Project resolution carried by the graph, as soon as the engine no longer forces it.
    e.graph_resolution();
    g.apply(Command::SetResolution { resolution: [40, 20] }).unwrap();
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert_eq!(e.resolution(), (40, 20));
    assert_eq!(e.size(m), Some((40, 20)));
    assert_eq!(e.size(b), Some((40, 20)));
    assert_eq!(e.size(a), Some((16, 8)));
}

#[test]
fn rgba8_format_and_pool_by_resolution_and_format() {
    use projekt_graph::resolution::*;
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let c = add_node(&mut g, "texture.color");
    param(&mut g, c, "color", ParamValue::Color([1.0, 0.0, 0.2, 1.0]));
    int(&mut g, c, PARAM_FORMAT, TextureFormat::Rgba8 as i32);
    let sh = add_node(&mut g, "texture.shader");
    param(
        &mut g,
        sh,
        "code",
        ParamValue::Text("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return sample_texture(a, uv); }".into()),
    );
    link(&mut g, c, sh, "a");
    int(&mut g, sh, PARAM_FORMAT, TextureFormat::Rgba8 as i32);
    e.evaluate(g.graph(), 0.0, &[sh]).unwrap();
    assert!(e.error(sh).is_none(), "{:?}", e.error(sh));
    assert_eq!(e.format(c), Some(TextureFormat::Rgba8));
    assert_eq!(e.read_rgba8(c).unwrap().get_pixel(0, 0).0, [255, 0, 51, 255]);
    assert_eq!(e.read_rgba8(sh).unwrap().get_pixel(5, 5).0, [255, 0, 51, 255]);
    assert_eq!(e.created_textures(), 2);
    // Back to the float format: new texture, the old one (RGBA8) goes back to the pool.
    int(&mut g, sh, PARAM_FORMAT, TextureFormat::Rgba16Float as i32);
    e.evaluate(g.graph(), 0.0, &[sh]).unwrap();
    assert_eq!(e.format(sh), Some(TextureFormat::Rgba16Float));
    assert_eq!(e.read_rgba8(sh).unwrap().get_pixel(5, 5).0, [255, 0, 51, 255]);
    assert_eq!(e.created_textures(), 3);
    assert_eq!(e.free_textures(), 1);
    // A new RGBA8 node of the same size takes the texture from the pool.
    let c2 = add_node(&mut g, "texture.color");
    int(&mut g, c2, PARAM_FORMAT, TextureFormat::Rgba8 as i32);
    e.evaluate(g.graph(), 0.0, &[c2]).unwrap();
    assert_eq!(e.created_textures(), 3);
    assert_eq!(e.free_textures(), 0);
}

fn bind_channel(g: &mut History, node: NodeId, param: &str, source: NodeId, channel: &str, scale: f32, offset: f32) {
    let mut l = projekt_graph::Binding::new(source, channel);
    l.scale = scale;
    l.offset = offset;
    g.apply(Command::BindParam { node, param: param.into(), binding: l }).unwrap();
}

#[test]
fn noise_whose_scale_is_bound_to_an_lfo() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let lfo = add_node(&mut g, "value.lfo");
    param(&mut g, lfo, "frequency", ParamValue::Float(1.0));
    let b = add_node(&mut g, "texture.noise");
    param(&mut g, b, "speed", ParamValue::Float(0.0));
    // Control: without a binding, two times give the same image.
    e.evaluate(g.graph(), 0.1, &[b]).unwrap();
    let t1 = e.read_rgba8(b).unwrap();
    e.evaluate(g.graph(), 0.35, &[b]).unwrap();
    assert_eq!(t1, e.read_rgba8(b).unwrap());
    // Bound: scale = 8 + 6 * lfo, so the image follows time.
    bind_channel(&mut g, b, "scale", lfo, "value", 6.0, 8.0);
    e.evaluate(g.graph(), 0.1, &[b]).unwrap();
    let a = e.read_rgba8(b).unwrap();
    let v1 = e.bound_value(b, "scale").cloned();
    e.evaluate(g.graph(), 0.35, &[b]).unwrap();
    let c = e.read_rgba8(b).unwrap();
    let v2 = e.bound_value(b, "scale").cloned();
    assert_ne!(a, c);
    assert_ne!(v1, v2);
    assert!(e.warning(b).is_none());
    // Unbinding gives back the base value.
    g.apply(Command::UnbindParam { node: b, param: "scale".into() }).unwrap();
    e.evaluate(g.graph(), 0.35, &[b]).unwrap();
    assert!(e.bound_value(b, "scale").is_none());
    assert_eq!(e.read_rgba8(b).unwrap(), t1);
}

#[test]
fn missing_channel_base_value_and_warning() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let lfo = add_node(&mut g, "value.lfo");
    let b = add_node(&mut g, "texture.noise");
    param(&mut g, b, "speed", ParamValue::Float(0.0));
    e.evaluate(g.graph(), 0.0, &[b]).unwrap();
    let base = e.read_rgba8(b).unwrap();
    bind_channel(&mut g, b, "scale", lfo, "does_not_exist", 6.0, 8.0);
    e.evaluate(g.graph(), 0.0, &[b]).unwrap();
    assert!(e.warning(b).is_some_and(|a| a.contains("does_not_exist")));
    assert!(e.bound_value(b, "scale").is_none());
    assert_eq!(e.read_rgba8(b).unwrap(), base);
}

/// Test graph: color -> blur -> feedback -> mix.a; noise -> mix.b; mix -> output.
fn graph_to_group() -> (History, [NodeId; 6]) {
    let mut g = History::new(Graph::new());
    let c = add_node(&mut g, "texture.color");
    param(&mut g, c, "color", ParamValue::Color([0.9, 0.2, 0.1, 1.0]));
    let f = add_node(&mut g, "texture.blur");
    let r = add_node(&mut g, "texture.feedback");
    let b = add_node(&mut g, "texture.noise");
    let m = add_node(&mut g, "texture.mix");
    let s = add_node(&mut g, "output.screen");
    link(&mut g, c, f, "input");
    link(&mut g, f, r, "input");
    link(&mut g, r, m, "a");
    link(&mut g, b, m, "b");
    link(&mut g, m, s, "input");
    (g, [c, f, r, b, m, s])
}

#[test]
fn render_is_identical_before_and_after_grouping() {
    let Some(mut e) = engine() else { return };
    let (mut g, [c, f, r, _, m, s]) = graph_to_group();
    let render = |e: &mut Engine, g: &Graph| {
        for i in 0..3 {
            e.evaluate(g, i as f32 * 0.1, &[s]).unwrap();
        }
        e.read_rgba8(s).unwrap()
    };
    let before = render(&mut e, g.graph());
    // Group the middle, then a nested component: same image, no error.
    let comp = g.apply(Command::Group { nodes: vec![f, r, m], name: None }).unwrap().created.unwrap();
    g.apply(Command::Group { nodes: vec![f], name: Some("Sous".into()) }).unwrap();
    let mut e2 = engine().unwrap();
    let after = render(&mut e2, g.graph());
    assert_eq!(before, after);
    for n in [c, f, r, m, s] {
        assert!(e2.error(n).is_none(), "{n:?} : {:?}", e2.error(n));
    }
    // The same engine, re-evaluated after grouping: nothing is recomputed (per-node caches kept).
    let report = e.evaluate(g.graph(), 0.2, &[s]).unwrap();
    assert!(!report.recomputed.contains(&f) && !report.recomputed.contains(&m), "{report:?}");
    assert_eq!(e.read_rgba8(s).unwrap(), before);
    // The component itself is never evaluated.
    assert!(!report.recomputed.contains(&comp) && !report.reused.contains(&comp));
}

#[test]
fn two_instances_of_a_component_each_have_their_own_state() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let c1 = add_node(&mut g, "texture.color");
    param(&mut g, c1, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
    let c2 = add_node(&mut g, "texture.color");
    param(&mut g, c2, "color", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
    let r = add_node(&mut g, "texture.feedback");
    link(&mut g, c1, r, "input");
    let comp = g.apply(Command::Group { nodes: vec![r], name: None }).unwrap().created.unwrap();
    // Second instance, imported from the component file and linked to the other color.
    let file = g.graph().export_component(comp).unwrap();
    let (cmd, copy) = file.import_command(g.graph(), [0.0, 300.0], None).unwrap();
    g.apply(cmd).unwrap();
    let input = g.graph().inputs_of(copy)[0].name.clone();
    g.apply(Command::Connect { from: (c2, "output".into()), to: (copy, input) }).unwrap();
    let r2 = g.graph().children(Some(copy)).find(|n| n.kind == "texture.feedback").unwrap().id;
    for i in 0..3 {
        e.evaluate(g.graph(), i as f32, &[r, r2]).unwrap();
    }
    assert_eq!(e.read_rgba8(r).unwrap().get_pixel(0, 0).0, [255, 0, 0, 255]);
    assert_eq!(e.read_rgba8(r2).unwrap().get_pixel(0, 0).0, [0, 0, 255, 255]);
}

/// Example `pendules-ableton.projekt`: the Ableton transport position moves the
/// pendulums (at 0 they are aligned, almost black image), and a note on slot 1 produces a flash.
#[test]
fn ableton_pendulums_follow_the_position_and_flash() {
    use std::time::{Duration, Instant};
    let Some(mut e) = engine() else { return };
    let g = Graph::from_json(include_str!("../../../tests/fixtures/pendules-ableton.projekt")).unwrap();
    let output = g.nodes().find(|n| n.kind == "output.screen").unwrap().id;
    let t0 = Instant::now();
    // Frame after 30 evaluated frames, with the transport stopped at `beats` and the `messages` received.
    let render = |e: &mut crate::Engine, beats: f32, messages: &[(Duration, projekt_link_core::osc::Incoming)]| {
        let mut received = vec![(Duration::ZERO, msg_transport(false, 120.0, beats, 4, 4))];
        received.extend_from_slice(messages);
        e.set_ableton(Some(simulated_ableton(t0, &received, Duration::ZERO)));
        for k in (0..30).rev() {
            e.evaluate(&g, -(k as f32) / 30.0, &[output]).unwrap();
        }
        e.read_rgba8(output).unwrap()
    };
    let brightness = |img: &image::RgbaImage| {
        let total: f64 = img.pixels().map(|p| p.0[..3].iter().map(|c| *c as f64).sum::<f64>()).sum();
        total / (3.0 * img.pixels().count() as f64)
    };

    let zero = render(&mut e, 0.0, &[]);
    let p100 = render(&mut e, 100.0, &[]);
    let p101 = render(&mut e, 101.0, &[]);
    assert!(brightness(&zero) < 2.0, "at position 0, almost black image ({})", brightness(&zero));
    assert!(brightness(&p100) > 10.0, "at position 100, non-black image ({})", brightness(&p100));
    assert!(p100.pixels().zip(p101.pixels()).any(|(a, b)| a != b), "the image does not change with the position");

    // A note on slot 1 (strike mode) makes the output flash.
    let strike = render(&mut e, 100.0, &[(Duration::ZERO, msg_note(1, 60, 1.0))]);
    assert!(
        brightness(&strike) > brightness(&p100) + 20.0,
        "the note does not flash: {} versus {}",
        brightness(&strike),
        brightness(&p100)
    );
}

/// Project `soleil.projekt`: video of the Sun (`media/soleil.mp4`), contours, 3D relief, particles,
/// datamosh, overlay, reactive to audio and Ableton.
const SUN: &str = include_str!("../../../tests/fixtures/soleil.projekt");

/// Average luminance (0 to 255) of the image, RGB channels.
fn average_luma(img: &image::RgbaImage) -> f64 {
    let total: f64 = img.pixels().map(|p| p.0[..3].iter().map(|c| *c as f64).sum::<f64>()).sum();
    total / (3.0 * img.pixels().count() as f64)
}

/// Render of the Sun project after 30 evaluated frames, the last at t = 1 s (locked mode).
fn render_sun(e: &mut crate::Engine, g: &Graph) -> image::RgbaImage {
    let output = g.nodes().find(|n| n.kind == "output.screen").unwrap().id;
    for k in (0..30).rev() {
        e.evaluate(g, 1.0 - k as f32 / 30.0, &[output]).unwrap();
    }
    e.read_rgba8(output).unwrap()
}

/// Errors of the project nodes, except `audio.analysis` (which depends on the machine's device)
/// and except the `tolerated` names.
fn sun_errors(e: &crate::Engine, g: &Graph, tolerated: &[&str]) -> Vec<String> {
    g.nodes()
        .filter(|n| n.kind != "audio.analysis" && !tolerated.contains(&n.name.as_str()))
        .filter_map(|n| e.error(n.id).map(|m| format!("\"{}\": {m}", n.name)))
        .collect()
}

/// Empty folder, specific to the test, where the project media is stored.
fn sun_folder(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("projekt-sun-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Replacement `media/soleil.mp4`, generated by ffmpeg: bright disc on a dark background with grain.
/// Returns `false` if ffmpeg is missing (the test is then skipped).
#[cfg(feature = "video")]
fn sun_generated(folder: &std::path::Path, size: &str, seconds: u32) -> bool {
    std::fs::create_dir_all(folder.join("media")).unwrap();
    std::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!(
            "nullsrc=s={size}:r=25,geq=lum='min(255,255*exp(-((X-W/2)*(X-W/2)+(Y-H/2)*(Y-H/2))/(2*(H/4)*(H/4)))+30*random(1))':cb=128:cr=170"
        ))
        .args(["-t", &seconds.to_string(), "-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(folder.join("media").join("soleil.mp4"))
        .status()
        .is_ok_and(|s| s.success())
}

/// Without `media/soleil.mp4`, only the video node reports the error and the orange fallback (animated
/// noise and color map, under the video) gives a non-black image.
#[test]
fn sun_without_video_renders_the_fallback() {
    let Some(mut e) = engine() else { return };
    let folder = sun_folder("sans-video");
    e.set_project_folder(Some(&folder));
    let g = Graph::from_json(SUN).unwrap();
    let img = render_sun(&mut e, &g);
    let video = g.nodes().find(|n| n.kind == "texture.video").unwrap();
    assert!(e.error(video.id).is_some(), "the missing video must be reported on its node");
    let unexpected = sun_errors(&e, &g, &[video.name.as_str()]);
    assert!(unexpected.is_empty(), "unexpected node errors: {unexpected:?}");
    let average = average_luma(&img);
    assert!(average > 3.0, "black fallback: average luminance {average:.1}");
    let _ = std::fs::remove_dir_all(&folder);
}

/// With a (generated) video of the Sun, the project renders with no node error at all.
#[cfg(feature = "video")]
#[test]
fn sun_renders_with_the_video() {
    let Some(mut e) = engine() else { return };
    let folder = sun_folder("avec-video");
    if !sun_generated(&folder, "640x360", 2) {
        eprintln!("test skipped: ffmpeg unavailable");
        return;
    }
    e.set_project_folder(Some(&folder));
    let g = Graph::from_json(SUN).unwrap();
    let img = render_sun(&mut e, &g);
    let errors = sun_errors(&e, &g, &[]);
    assert!(errors.is_empty(), "node errors: {errors:?}");
    let average = average_luma(&img);
    assert!(average > 3.0, "black image: average luminance {average:.1}");
    let _ = std::fs::remove_dir_all(&folder);
}

/// Frame rate of the Sun project in 1080p, with a generated 1080p video. Ignored by default:
/// `cargo test -p projekt-engine --release sun_1080p_frame_rate -- --ignored --nocapture`.
/// The final readback of the image waits for the GPU commands to finish, as in the video node measurement.
#[cfg(feature = "video")]
#[test]
#[ignore]
fn sun_1080p_frame_rate() {
    let Some(mut e) = engine() else { return };
    e.set_resolution(1920, 1080);
    let folder = sun_folder("cadence");
    if !sun_generated(&folder, "1920x1080", 4) {
        eprintln!("measurement skipped: ffmpeg unavailable");
        return;
    }
    e.set_project_folder(Some(&folder));
    let g = Graph::from_json(SUN).unwrap();
    let output = g.nodes().find(|n| n.kind == "output.screen").unwrap().id;
    // Warm-up: opening the video, filling the states (feedback, particles).
    for k in 0..30 {
        e.evaluate(&g, k as f32 / 60.0, &[output]).unwrap();
    }
    let frame_count = 300;
    let start = std::time::Instant::now();
    for k in 0..frame_count {
        e.evaluate(&g, (30 + k) as f32 / 60.0, &[output]).unwrap();
    }
    let _ = e.read_rgba8(output).unwrap();
    let seconds = start.elapsed().as_secs_f64();
    eprintln!("sun 1080p: {frame_count} frames in {seconds:.2} s, {:.1} fps", frame_count as f64 / seconds);
    let _ = std::fs::remove_dir_all(&folder);
}

// Helpers for the `ableton.*` nodes: a simulated Ableton state, built from the same OSC
// messages as the Projekt Link plugin (`LinkState::apply`), without network or Live.

use projekt_link::LinkSnapshot;
use projekt_link_core::{Event, osc::Incoming};
use std::time::{Duration, Instant};

/// Simulated Ableton state: the `messages` arrive at their instant (offset from `t0`), and the image
/// is read at `t0 + readback`.
pub(crate) fn simulated_ableton(t0: Instant, messages: &[(Duration, Incoming)], readback: Duration) -> LinkSnapshot {
    let mut state = projekt_link::LinkState::default();
    for (offset, message) in messages {
        state.apply(message, t0 + *offset);
    }
    LinkSnapshot { state, at: t0 + readback }
}

pub(crate) fn msg_transport(playing: bool, bpm: f32, beats: f32, num: i32, den: i32) -> Incoming {
    Incoming::Event(Event::Transport { playing, bpm, beats, num, den })
}

/// Attack of a note (`velocity` 0 to 1).
pub(crate) fn msg_note(slot: u8, note: u8, velocity: f32) -> Incoming {
    Incoming::Event(Event::Note { slot, note, velocity, channel: 1 })
}

/// Release of a note (velocity 0).
pub(crate) fn msg_note_off(slot: u8, note: u8) -> Incoming {
    msg_note(slot, note, 0.0)
}

pub(crate) fn msg_macro(slot: u8, index: u8, value: f32) -> Incoming {
    Incoming::Event(Event::Macro { slot, index, value })
}

pub(crate) fn msg_level(slot: u8, rms: f32, peak: f32) -> Incoming {
    Incoming::Event(Event::Level { slot, rms, peak })
}

/// `hello` of a Projekt Link plugin on a slot (presence valid for 5 s).
pub(crate) fn msg_hello(slot: u8) -> Incoming {
    Incoming::Hello { slot, kind: "fx".into(), version: "0.1".into() }
}

#[test]
fn wgsl_shader_p5_to_p8_and_two_colors() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let s = add_node(&mut g, "texture.shader");
    param(
        &mut g,
        s,
        "code",
        ParamValue::Text(
            "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(p5 + p6, p7, p8, 1.0) * 0.5 + c1 * 0.25 + c2 * 0.25; }"
                .into(),
        ),
    );
    param(&mut g, s, "p5", ParamValue::Float(0.5));
    param(&mut g, s, "p6", ParamValue::Float(0.5));
    param(&mut g, s, "p7", ParamValue::Float(1.0));
    param(&mut g, s, "p8", ParamValue::Float(0.0));
    param(&mut g, s, "c1", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
    param(&mut g, s, "c2", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert!(e.error(s).is_none(), "{:?}", e.error(s));
    // r = 0.5, g = 0.5 + 0.25, b = 0 + 0.25, a = 1.
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(3, 3).0, [128, 191, 64, 255]);
}

#[test]
fn glsl_shader_p5_to_p8_and_two_colors() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let s = add_node(&mut g, "texture.glsl");
    param(
        &mut g,
        s,
        "code",
        ParamValue::Text(
            "vec4 image(vec2 uv, float t) { return vec4(p5 + p6, p7, p8, 1.0) * 0.5 + c1 * 0.25 + c2 * 0.25; }".into(),
        ),
    );
    param(&mut g, s, "p5", ParamValue::Float(0.5));
    param(&mut g, s, "p6", ParamValue::Float(0.5));
    param(&mut g, s, "p7", ParamValue::Float(1.0));
    param(&mut g, s, "p8", ParamValue::Float(0.0));
    param(&mut g, s, "c1", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
    param(&mut g, s, "c2", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert!(e.error(s).is_none(), "{:?}", e.error(s));
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(3, 3).0, [128, 191, 64, 255]);
}

#[test]
fn wgsl_shader_p16_and_input_d() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let green = add_node(&mut g, "texture.color");
    param(&mut g, green, "color", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
    let s = add_node(&mut g, "texture.shader");
    param(
        &mut g,
        s,
        "code",
        ParamValue::Text("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(p16, sample_texture(d, uv).g, 0.0, 1.0); }".into()),
    );
    param(&mut g, s, "p16", ParamValue::Float(0.5));
    link(&mut g, green, s, "d");
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert!(e.error(s).is_none(), "{:?}", e.error(s));
    // r = p16, g = the green of input d, b = 0, a = 1.
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(3, 3).0, [128, 255, 0, 255]);
}

#[test]
fn glsl_shader_p16_and_input_d() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let green = add_node(&mut g, "texture.color");
    param(&mut g, green, "color", ParamValue::Color([0.0, 1.0, 0.0, 1.0]));
    let s = add_node(&mut g, "texture.glsl");
    param(
        &mut g,
        s,
        "code",
        ParamValue::Text("vec4 image(vec2 uv, float t) { return vec4(p16, texture(iChannel3, uv).g, 0.0, 1.0); }".into()),
    );
    param(&mut g, s, "p16", ParamValue::Float(0.5));
    link(&mut g, green, s, "d");
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert!(e.error(s).is_none(), "{:?}", e.error(s));
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(3, 3).0, [128, 255, 0, 255]);
}

#[test]
fn colour_component_bound_to_a_channel_changes_the_colour() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let k = add_node(&mut g, "channels.constant");
    param(&mut g, k, "channels", ParamValue::Text("vert = 0.5".into()));
    let s = add_node(&mut g, "texture.shader");
    param(&mut g, s, "code", ParamValue::Text("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return c1; }".into()));
    param(&mut g, s, "c1", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
    // Only the green component is driven by the channel: the other ones keep the picked colour.
    bind_channel(&mut g, s, "c1.g", k, "vert", 1.0, 0.0);
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert!(e.error(s).is_none(), "{:?}", e.error(s));
    assert_eq!(e.bound_value(s, "c1"), Some(&ParamValue::Color([0.0, 0.5, 0.0, 1.0])));
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(3, 3).0, [0, 128, 0, 255]);
}

#[cfg(test)]
mod usages_tests {
    use super::engine;
    use crate::{create_texture, wgpu_format, node_usages};
    use projekt_graph::TextureFormat;

    /// Each node format: storage is only requested if wgpu guarantees it, and the created texture
    /// carries exactly these usages. The list is exhaustive (a new format forces adding it
    /// here).
    #[test]
    fn each_node_format_has_the_usages_wgpu_accepts() {
        let Some(e) = engine() else { return };
        for f in [TextureFormat::Rgba16Float, TextureFormat::Rgba8] {
            match f {
                TextureFormat::Rgba16Float | TextureFormat::Rgba8 => {}
            }
            let guaranteed = wgpu_format(f)
                .guaranteed_format_features(wgpu::Features::empty())
                .allowed_usages
                .contains(wgpu::TextureUsages::STORAGE_BINDING);
            let usages = node_usages(f);
            assert_eq!(usages.contains(wgpu::TextureUsages::STORAGE_BINDING), guaranteed, "{f:?}");
            assert!(usages.contains(wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT), "{f:?}");
            let t = create_texture(e.device(), 16, 8, f, "test.usages");
            assert_eq!(t.texture.usage(), usages, "{f:?}");
        }
    }
}

#[test]
fn heavy_node_comes_first_in_gpu_cost() {
    let Some(mut e) = exclusive_engine() else { return };
    if !e.gpu_timing_available() {
        eprintln!("test skipped: GPU timing queries unavailable");
        return;
    }
    e.set_resolution(512, 288);
    let mut g = History::new(Graph::new());
    let light = add_node(&mut g, "texture.color");
    let heavy = add_node(&mut g, "texture.shader");
    let output = add_node(&mut g, "output.screen");
    link(&mut g, heavy, output, "input");
    let code = |n: u32| {
        format!(
            "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {{ var a = uv.x; for (var i = 0u; i < 40000u; i = i + 1u) {{ a = sin(a * 1.0001 + uv.y) + cos(a); }} return vec4<f32>(a * 0.0 + {}.0 / 1000.0, 0.0, 0.0, 1.0); }}",
            n % 1000
        )
    };
    for i in 0..60u32 {
        param(&mut g, heavy, "code", ParamValue::Text(code(i)));
        param(&mut g, light, "color", ParamValue::Color([i as f32 / 60.0, 0.0, 0.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[light, output]).unwrap();
        let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
    }
    e.evaluate(g.graph(), 0.0, &[light, output]).unwrap();
    let costs = e.gpu_costs();
    assert!(e.gpu_frame().is_some(), "no frame measurement read back");
    assert!(costs.len() >= 2, "costs: {costs:?}");
    assert_eq!(costs[0].0, heavy, "the heavy node must be first: {costs:?}");
    assert!(costs[0].1 > e.gpu_cost(light).unwrap(), "{costs:?}");
    assert!(e.output_frame_rate() > 0.0);
}

#[test]
fn gpu_memory_counts_the_node_textures_and_the_pool() {
    let Some(mut e) = engine() else { return };
    let mut g = History::new(Graph::new());
    let c = add_node(&mut g, "texture.color");
    let c2 = add_node(&mut g, "texture.color");
    e.evaluate(g.graph(), 0.0, &[c, c2]).unwrap();
    let format = e.format(c).unwrap();
    let (w, h) = e.size(c).unwrap();
    let one = crate::texture_bytes(w, h, 1, crate::bytes_per_pixel(format));
    let memory = e.gpu_memory();
    assert_eq!(memory.nodes.len(), 2);
    assert!(memory.nodes.iter().all(|n| n.bytes == one), "{memory:?}");
    assert_eq!(memory.pool, 0);
    assert_eq!(memory.total(), 2 * one);
    // Removed node: its texture goes back to the pool, which the estimate counts apart.
    g.apply(Command::RemoveNode { node: c2 }).unwrap();
    e.evaluate(g.graph(), 0.0, &[c]).unwrap();
    let memory = e.gpu_memory();
    assert_eq!(memory.pool, one);
    assert_eq!(memory.nodes, vec![crate::NodeMemory { node: c, bytes: one }]);
    assert_eq!(memory.total(), 2 * one);
}
