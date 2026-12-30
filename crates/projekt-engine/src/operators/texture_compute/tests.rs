use super::*;
use crate::Engine;
use crate::tests::*;
use projekt_graph::{Graph, History, NodeId, ParamValue};

/// Writes `value` (0 to 1) in the red of every pixel.
const SHOW: &str = "fn show(id: vec3<u32>, value: f32) { textureStore(output, id.xy, vec4<f32>(value, 0.0, 0.0, 1.0)); }\n";

/// Counts the frames in the element 0 and shows the count, up to 10.
const COUNTER: &str = "fn compute(id: vec3<u32>) {
    if (pass_index == 0u) { if (id.x == 0u) { state[0].x += 1.0; } return; }
    textureStore(output, id.xy, vec4<f32>(state[0].x / 10.0, 0.0, 0.0, 1.0));
}";

fn scene(code: &str, grid: i32, count: i32, passes: i32) -> Option<(TestEngine, History, NodeId)> {
    let e = engine()?;
    let mut g = History::new(Graph::new());
    let n = add_node(&mut g, "texture.compute");
    set_code(&mut g, n, code);
    int(&mut g, n, "grid", grid);
    int(&mut g, n, "count", count);
    int(&mut g, n, "passes", passes);
    Some((e, g, n))
}

fn set_code(g: &mut History, n: NodeId, code: &str) {
    param(g, n, "code", ParamValue::Text(code.into()));
}

fn evaluate(e: &mut Engine, g: &History, n: NodeId, time: f32) {
    e.evaluate(g.graph(), time, &[n]).unwrap();
}

fn pixel(e: &Engine, n: NodeId, x: u32, y: u32) -> [u8; 4] {
    e.read_rgba8(n).unwrap().get_pixel(x, y).0
}

/// Value shown by [`COUNTER`]: it only grows with the count.
fn counted(e: &Engine, n: NodeId) -> u8 {
    pixel(e, n, 5, 5)[0]
}

#[test]
fn every_pixel_of_the_output_is_written_with_its_position() {
    let code = "fn compute(id: vec3<u32>) {
        let right = f32(f32(id.x) + 0.5 > resolution.x * 0.5);
        let last = f32(all(vec2<f32>(id.xy) + 1.0 == resolution));
        textureStore(output, id.xy, vec4<f32>(right, last, f32(id.z), 1.0));
    }";
    for format in [TextureFormat::Rgba16Float, TextureFormat::Rgba8] {
        let Some((mut e, mut g, n)) = scene(code, 0, 1, 1) else { return };
        e.set_resolution(61, 35);
        int(&mut g, n, projekt_graph::resolution::PARAM_FORMAT, format as i32);
        evaluate(&mut e, &g, n, 0.0);
        assert_eq!((e.error(n), e.format(n)), (None, Some(format)));
        assert_eq!(pixel(&e, n, 0, 0), [0, 0, 0, 255]);
        assert_eq!(pixel(&e, n, 60, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&e, n, 60, 34), [255, 255, 0, 255]);
    }
}

#[test]
fn the_state_persists_and_a_change_of_code_keeps_it() {
    let Some((mut e, mut g, n)) = scene(COUNTER, 3, 1, 2) else { return };
    let mut seen = Vec::new();
    for k in 0..6 {
        evaluate(&mut e, &g, n, k as f32 / 60.0);
        assert_eq!(e.error(n), None);
        seen.push(counted(&e, n));
    }
    assert!(seen.is_sorted_by(|a, b| a < b), "the state does not accumulate: {seen:?}");
    // The seventh frame, with another code: green if the state is still 6.
    set_code(&mut g, n, "fn compute(id: vec3<u32>) { textureStore(output, id.xy, vec4<f32>(0.0, f32(state[0].x == 6.0 && frame == 6u), 0.0, 1.0)); }");
    int(&mut g, n, "grid", 0);
    evaluate(&mut e, &g, n, 0.1);
    assert_eq!((e.error(n), pixel(&e, n, 5, 5)), (None, [0, 255, 0, 255]));
}

#[test]
fn reset_and_a_new_count_restart_from_zero() {
    let Some((mut e, mut g, n)) = scene(COUNTER, 3, 1, 2) else { return };
    evaluate(&mut e, &g, n, 0.0);
    let first = counted(&e, n);
    let mut time = 0.0;
    let mut run = |e: &mut Engine, g: &History, frames: u32| {
        for _ in 0..frames {
            time += 0.02;
            evaluate(e, g, n, time);
            assert_eq!(e.error(n), None);
        }
        counted(e, n)
    };
    let third = run(&mut e, &g, 2);
    assert!(third > first);
    param(&mut g, n, "reset", ParamValue::Bool(true));
    assert_eq!(run(&mut e, &g, 3), first, "held at the start while reset is true");
    param(&mut g, n, "reset", ParamValue::Bool(false));
    assert_eq!(run(&mut e, &g, 2), third);
    int(&mut g, n, "count", 5000);
    assert_eq!(run(&mut e, &g, 1), first, "a new count restarts");
    assert_eq!(run(&mut e, &g, 2), third);
    e.set_resolution(48, 20);
    assert_eq!(run(&mut e, &g, 1), first, "a new output size restarts");
}

/// Each element is reached once, and only them, whatever their number.
#[test]
fn a_pass_over_the_elements_reaches_each_of_them_once() {
    // Pass 0: each element adds 1 to itself. Pass 1: green if they all hold exactly 1.
    let code = "fn compute(id: vec3<u32>) {
        if (pass_index == 0u) { state[id.x] += vec4<f32>(1.0, f32(id.x), 0.0, 0.0); return; }
        let i = min(id.y * 64u + id.x, count - 1u);
        let good = all(state[i].xy == vec2<f32>(1.0, f32(i))) && arrayLength(&state) == count;
        textureStore(output, id.xy, vec4<f32>(f32(!good), f32(good), 0.0, 1.0));
    }";
    for count in [1, 7, 64, 65, 1000, 2304] {
        let Some((mut e, g, n)) = scene(code, 3, count, 2) else { return };
        evaluate(&mut e, &g, n, 0.0);
        assert_eq!(e.error(n), None);
        let image = e.read_rgba8(n).unwrap();
        assert!(image.pixels().all(|p| p.0 == [0, 255, 0, 255]), "count {count}");
    }
}

#[test]
fn the_passes_run_in_order_and_see_the_writes_of_the_previous_ones() {
    // Horner scheme: the result depends on the order of the passes.
    let code = "fn compute(id: vec3<u32>) {
        if (pass_index + 1u < pass_count) {
            state[id.x].x = state[id.x].x * 10.0 + f32(pass_index + 1u);
            return;
        }
        textureStore(output, id.xy, vec4<f32>(0.0, f32(state[count - 1u].x == 1234.0), 0.0, 1.0));
    }";
    let Some((mut e, g, n)) = scene(code, 3, 100, 5) else { return };
    evaluate(&mut e, &g, n, 0.0);
    assert_eq!((e.error(n), pixel(&e, n, 3, 3)), (None, [0, 255, 0, 255]));
}

#[test]
fn previous_is_the_image_of_the_previous_frame() {
    // The white column moves one pixel to the right per frame.
    let code = "fn compute(id: vec3<u32>) {
        var value = f32(id.x == 0u);
        if (frame > 0u) { value = textureLoad(previous, vec2<i32>(id.xy) - vec2<i32>(1, 0), 0).r * f32(id.x > 0u); }
        textureStore(output, id.xy, vec4<f32>(value, 0.0, 0.0, 1.0));
    }";
    let Some((mut e, g, n)) = scene(code, 0, 1, 1) else { return };
    for k in 0..4 {
        evaluate(&mut e, &g, n, k as f32 / 60.0);
        assert_eq!(e.error(n), None);
        let lit: Vec<u32> = (0..64).filter(|&x| pixel(&e, n, x, 9)[0] == 255).collect();
        assert_eq!(lit, [k]);
    }
}

#[test]
fn inputs_channels_and_parameters_reach_the_code() {
    let code = "fn compute(id: vec3<u32>) {
        let image = sample_texture(b, vec2<f32>(0.5)).r == 1.0 && sample_texture(a, vec2<f32>(0.5)).a == 0.0;
        let values = channel_count == 1u && channel(0u) == 0.75 && channel(1u) == 0.0;
        let settings = p1 == 1.0 && p8 == 8.0 && p16 == 16.0 && c1.g == 0.5 && c2.b == 0.25;
        textureStore(output, id.xy, vec4<f32>(f32(image), f32(values), f32(settings), 1.0));
    }";
    let Some((mut e, mut g, n)) = scene(code, 0, 1, 1) else { return };
    let red = add_node(&mut g, "texture.color");
    param(&mut g, red, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
    link(&mut g, red, n, "b");
    let constant = add_node(&mut g, "channels.constant");
    param(&mut g, constant, "channels", ParamValue::Text("level = 0.75".into()));
    link(&mut g, constant, n, "channels");
    for i in [1, 8, 16] {
        param(&mut g, n, &format!("p{i}"), ParamValue::Float(i as f32));
    }
    param(&mut g, n, "c1", ParamValue::Color([0.0, 0.5, 0.0, 1.0]));
    param(&mut g, n, "c2", ParamValue::Color([0.0, 0.0, 0.25, 1.0]));
    evaluate(&mut e, &g, n, 0.0);
    assert_eq!((e.error(n), pixel(&e, n, 3, 3)), (None, [255, 255, 255, 255]));
}

#[test]
fn invalid_code_gives_its_line_and_keeps_the_image_and_the_state() {
    let Some((mut e, mut g, n)) = scene(COUNTER, 3, 1, 2) else { return };
    evaluate(&mut e, &g, n, 0.0);
    evaluate(&mut e, &g, n, 0.1);
    let second = counted(&e, n);
    set_code(&mut g, n, "fn compute(id: vec3<u32>) {\n    let x = 1.0;\n    state[0] = unknown_name;\n}");
    for k in 2..5 {
        evaluate(&mut e, &g, n, k as f32 / 10.0);
        let error = e.error(n).expect("compile error").to_string();
        assert!(error.contains("unknown_name") && error.contains("wgsl:3:"), "{error}");
        assert_eq!(counted(&e, n), second);
    }
    set_code(&mut g, n, COUNTER);
    evaluate(&mut e, &g, n, 0.5);
    assert_eq!(e.error(n), None);
    let third = counted(&e, n);
    assert!(third > second, "state lost: {second} -> {third}");

    // A reset asked while the code is invalid is not forgotten.
    set_code(&mut g, n, "nothing");
    param(&mut g, n, "reset", ParamValue::Bool(true));
    evaluate(&mut e, &g, n, 0.6);
    param(&mut g, n, "reset", ParamValue::Bool(false));
    evaluate(&mut e, &g, n, 0.7);
    set_code(&mut g, n, COUNTER);
    evaluate(&mut e, &g, n, 0.8);
    assert!(counted(&e, n) < second, "the reset was lost");
}

/// The errors naga locates in the preamble are brought back to the last line of the code.
#[test]
fn an_error_of_contract_stays_inside_the_entered_code() {
    let Some(e) = engine() else { return };
    let hint = projekt_i18n::t!("engine.texture.compute.contract");
    for code in [
        "fn image() {\n}",
        "fn compute(id: vec2<u32>) {\n}",
        "fn compute(id: vec3<u32>) {\n    let x = 1.0;",
        "",
    ] {
        let error = compile(e.device(), code, wgpu::TextureFormat::Rgba16Float, 1).err().expect("refused");
        let lines = code.lines().count().max(1);
        assert!(error.contains(&hint) && error.contains(&format!("wgsl:{lines}:1")), "{code:?}: {error}");
        assert!(error.starts_with("error: ") && !error.starts_with("error: ."), "{code:?}: {error}");
    }
    // A name of the contract declared again: naga already points to the entered code.
    let code = "fn compute(id: vec3<u32>) {}\nfn channel(i: u32) -> f32 { return 0.0; }";
    let error = compile(e.device(), code, wgpu::TextureFormat::Rgba16Float, 1).err().expect("refused");
    assert!(error.contains("redefinition of `channel`") && error.contains("wgsl:2:"), "{error}");
}

#[test]
fn an_endless_loop_is_cut_in_every_pass_and_reported() {
    let endless = format!("{SHOW}fn compute(id: vec3<u32>) {{ var x = 0.0; loop {{ x += 1.0; }} show(id, f32(x > 0.0)); }}");
    for passes in [1, 16] {
        let Some((mut e, mut g, n)) = scene(&endless, 0, 1, passes) else { return };
        evaluate(&mut e, &g, n, 0.0);
        assert_eq!(e.error(n), None);
        assert_eq!(pixel(&e, n, 3, 3), [255, 0, 0, 255]);
        let budget = crate::fullscreen::shader_guard::LOOP_BUDGET / passes as u32;
        let expected = projekt_i18n::t!("engine.shader_guard.exceeded", budget = budget);
        let mut warning = None;
        for k in 1..20 {
            evaluate(&mut e, &g, n, k as f32 / 60.0);
            e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
            warning = e.warning(n).map(String::from);
            if warning.is_some() {
                break;
            }
        }
        assert_eq!(warning, Some(expected), "{passes} passes");
        // A corrected code no longer warns.
        set_code(&mut g, n, &format!("{SHOW}fn compute(id: vec3<u32>) {{ show(id, 0.0); }}"));
        evaluate(&mut e, &g, n, 1.0);
        assert_eq!((e.error(n), e.warning(n)), (None, None));
    }
}

#[test]
fn the_number_of_elements_follows_the_limits_of_the_device() {
    let limits = |binding: u32, buffer: u64| wgpu::Limits {
        max_storage_buffer_binding_size: binding.into(),
        max_buffer_size: buffer,
        ..Default::default()
    };
    assert_eq!(max_elements(&limits(1 << 27, 1 << 28)), 1 << 23);
    assert_eq!(max_elements(&limits(1 << 27, 1 << 20)), 1 << 16);
    // The largest state stays within the workgroups allowed per dimension.
    for count in [1u32, 64, 65, 1 << 23, 1 << 28] {
        let row = row_length(count);
        assert!(row.div_ceil(8) <= 65_535 && count.div_ceil(row).div_ceil(8) <= 65_535, "{count}");
        assert!(u64::from(row) * u64::from(row) >= u64::from(count));
    }
}

/// The default code draws, moves, and gives the same frames twice.
#[test]
fn the_default_code_is_alive_and_repeatable() {
    let render = || {
        let mut e = engine()?;
        e.set_resolution(1280, 720);
        e.set_offline(true);
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.compute");
        let mut images = Vec::new();
        for k in 0..60 {
            evaluate(&mut e, &g, n, k as f32 / 30.0);
            assert_eq!((e.error(n), e.warning(n)), (None, None));
            if k >= 58 {
                images.push(e.read_rgba8(n).unwrap());
            }
        }
        Some(images)
    };
    let (Some(first), Some(second)) = (render(), render()) else { return };
    assert!(first == second, "two offline renders differ");
    assert!(first[0] != first[1], "the image does not move");
    let lit = first[1].pixels().filter(|p| p.0[..3].iter().any(|&v| v > 60)).count();
    let share = lit as f32 / (1280.0 * 720.0);
    assert!((0.1..0.999).contains(&share), "share of lit pixels: {share}");
}
