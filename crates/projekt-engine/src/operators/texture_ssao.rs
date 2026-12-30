//! `texture.ssao`: screen-space ambient occlusion. From the linear depth published by
//! `texture.render3d` (`depth` output: 0 at `near`, 1 at `far`), the view-space position of each
//! pixel and its normal (reconstructed from the neighbouring depths) are recovered, then a
//! hemisphere of samples around the normal tells how much of the surroundings hides the pixel.
//! The result is smoothed by a bilateral blur (two separable passes that stop at depth
//! discontinuities) and multiplies the `image` input, or is shown alone (white: open,
//! black: enclosed).
//!
//! `near` and `far` must match the Render 3D node that produced the depth. `fov`, `shift_x` and
//! `shift_y` must too: they are read from the `camera` input when it is connected (the same camera
//! as the Render 3D), otherwise from the parameters.

use super::scene_3d::lens;
use crate::{Context, NodeTexture, OpResult, Operator, Uniforms, header, operator};

/// Shared by the passes: view-space position from a depth texel.
const COMMON: &str = r#"
// u.p = (near, far, tan(fov / 2), aspect), u.s.xy = lens shift in NDC, u.globals = (time, width, height, 0) of the output.
fn depth_size() -> vec2<f32> {
    return vec2<f32>(textureDimensions(depth));
}

fn depth_at(px: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(depth));
    return textureLoad(depth, clamp(px, vec2<i32>(0), size - vec2<i32>(1)), 0).r;
}

fn view_z(d: f32) -> f32 {
    return u.p.x + d * (u.p.y - u.p.x);
}

fn view_pos(px: vec2<i32>, d: f32) -> vec3<f32> {
    let uv = (vec2<f32>(px) + 0.5) / depth_size();
    let z = view_z(d);
    return vec3<f32>((uv.x * 2.0 - 1.0 + u.s.x) * u.p.z * u.p.w * z, (1.0 - uv.y * 2.0 + u.s.y) * u.p.z * z, -z);
}
"#;

/// Occlusion of each pixel, in red. `u.q` = (radius, intensity, bias, samples).
const OCCLUSION: &str = r#"
fn noise(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let size = depth_size();
    let px = vec2<i32>(in.uv * size);
    let d = depth_at(px);
    if d >= 0.9999 {
        return vec4<f32>(1.0);
    }
    let p = view_pos(px, d);
    // Normal from the neighbour (left or right, up or down) whose depth is closest.
    let dl = depth_at(px + vec2<i32>(-1, 0));
    let dr = depth_at(px + vec2<i32>(1, 0));
    let du = depth_at(px + vec2<i32>(0, -1));
    let dd = depth_at(px + vec2<i32>(0, 1));
    var ex = view_pos(px + vec2<i32>(1, 0), dr) - p;
    if abs(dl - d) < abs(dr - d) {
        ex = p - view_pos(px + vec2<i32>(-1, 0), dl);
    }
    var ey = view_pos(px + vec2<i32>(0, 1), dd) - p;
    if abs(du - d) < abs(dd - d) {
        ey = p - view_pos(px + vec2<i32>(0, -1), du);
    }
    var n = cross(ey, ex);
    if dot(n, n) < 1e-20 {
        return vec4<f32>(1.0);
    }
    n = normalize(n);
    var up = vec3<f32>(0.0, 1.0, 0.0);
    if abs(n.y) > 0.99 {
        up = vec3<f32>(1.0, 0.0, 0.0);
    }
    let t0 = normalize(cross(n, up));
    let b0 = cross(n, t0);
    let angle = 6.2831853 * noise(vec2<f32>(px));
    let t = t0 * cos(angle) + b0 * sin(angle);
    let b = cross(n, t);

    let radius = u.q.x;
    let count = i32(u.q.w);
    let distance = -p.z;
    var occlusion = 0.0;
    for (var i = 0; i < count; i++) {
        let f = (f32(i) + 0.5) / f32(count);
        let phi = f32(i) * 2.3999632;
        let ring = sqrt(1.0 - f * f);
        let local = vec3<f32>(ring * cos(phi), ring * sin(phi), f);
        let scale = mix(0.1, 1.0, f * f);
        let s = p + (t * local.x + b * local.y + n * local.z) * radius * scale;
        if s.z > -1e-4 {
            continue;
        }
        let ndc = vec2<f32>(s.x / (-s.z * u.p.z * u.p.w), s.y / (-s.z * u.p.z)) - u.s.xy;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        if uv.x < 0.0 || uv.y < 0.0 || uv.x >= 1.0 || uv.y >= 1.0 {
            continue;
        }
        let scene_z = view_z(depth_at(vec2<i32>(uv * size)));
        let range = smoothstep(0.0, 1.0, radius / max(abs(distance - scene_z), 1e-5));
        if scene_z < -s.z - u.q.z {
            occlusion += range;
        }
    }
    let ao = clamp(1.0 - u.q.y * occlusion / f32(count), 0.0, 1.0);
    return vec4<f32>(ao, ao, ao, 1.0);
}
"#;

/// Bilateral blur along `u.r.xy` (the step between two taps, in texels of the depth) up to `u.r.z`
/// depth texels: a tap counts less as its depth differs from the center's (scale `u.r.w`, in
/// view units). The occlusion is computed at half resolution; the blur samples it by uv.
const BLUR: &str = r#"
fn blurred(uv: vec2<f32>) -> f32 {
    let size = depth_size();
    let px = vec2<i32>(uv * size);
    let center = view_z(depth_at(px));
    let reach = u.r.z;
    let sigma = max(reach * 0.5, 0.5);
    var sum = 0.0;
    var total = 0.0;
    for (var k = -8; k <= 8; k++) {
        let offset = f32(k) * length(u.r.xy);
        if abs(offset) > reach + 0.001 {
            continue;
        }
        let at = px + vec2<i32>(u.r.xy * f32(k));
        let dz = (view_z(depth_at(at)) - center) / u.r.w;
        let w = exp(-offset * offset / (2.0 * sigma * sigma)) * exp(-dz * dz);
        sum += textureSampleLevel(ao, smp, (vec2<f32>(at) + 0.5) / size, 0.0).r * w;
        total += w;
    }
    return sum / max(total, 1e-6);
}
"#;

const BLUR_PASS: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let v = blurred(in.uv);
    return vec4<f32>(v, v, v, 1.0);
}
"#;

/// Second blur then composition: `u.q.x` = 1 shows the occlusion alone.
const FINAL_PASS: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let v = blurred(in.uv);
    let shown = textureSampleLevel(image, smp, in.uv, 0.0);
    if u.q.x > 0.5 {
        return vec4<f32>(v, v, v, 1.0);
    }
    return vec4<f32>(shown.rgb * v, shown.a);
}
"#;

#[derive(Default)]
struct Ssao {
    /// Occlusion and its horizontal blur, at half the output size, in the output format.
    work: Option<(NodeTexture, NodeTexture)>,
}

impl Operator for Ssao {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let depth = ctx.texture("depth").map(|t| t.view.clone()).ok_or_else(|| projekt_i18n::t!("engine.ssao.no_depth"))?;
        let occlusion = ctx.pipeline("texture.ssao.occlusion", &["depth"], || {
            format!("{}{COMMON}{OCCLUSION}", header(&["depth"]))
        })?;
        let blur = ctx.pipeline("texture.ssao.blur", &["depth", "ao"], || {
            format!("{}{COMMON}{BLUR}{BLUR_PASS}", header(&["depth", "ao"]))
        })?;
        let compose = ctx.pipeline("texture.ssao.compose", &["depth", "ao", "image"], || {
            format!("{}{COMMON}{BLUR}{FINAL_PASS}", header(&["depth", "ao", "image"]))
        })?;

        let (w, h) = (output.width, output.height);
        let half = (w.div_ceil(2), h.div_ceil(2));
        if self.work.as_ref().is_none_or(|(a, _)| (a.width, a.height, a.format) != (half.0, half.1, output.format)) {
            self.work = Some((
                ctx.create_texture(half.0, half.1, output.format),
                ctx.create_texture(half.0, half.1, output.format),
            ));
        }
        let (ao, tmp) = self.work.as_ref().expect("work textures").clone();

        let p = ctx.params;
        let near = p.float("near").max(1e-4);
        let far = p.float("far").max(near * 2.0);
        let (fov, [shift_x, shift_y]) = lens(ctx);
        let tan_half = (fov.to_radians() / 2.0).tan();
        let radius = p.float("radius").max(0.01);
        let aspect = ctx.texture("depth").map_or(1.0, |t| t.width as f32 / t.height.max(1) as f32);
        let blur_px = p.float("blur").clamp(0.0, 8.0);
        let globals = [0.0, w as f32, h as f32, 0.0];
        let base = Uniforms {
            p: [near, far, tan_half, aspect],
            q: [radius, p.float("intensity").max(0.0), p.float("bias").max(0.0), p.int("samples").clamp(4, 32) as f32],
            globals,
            s: [2.0 * shift_x, 2.0 * shift_y, 0.0, 0.0],
            ..Default::default()
        };
        ctx.draw(&occlusion, &ao.view, &base, &[&depth]);
        let (source, vertical) = if blur_px > 0.0 {
            // One tap per half-resolution texel: two texels of the depth.
            let u = Uniforms { r: [2.0, 0.0, blur_px, radius * 0.5], ..base };
            ctx.draw(&blur, &tmp.view, &u, &[&depth, &ao.view]);
            (&tmp, [0.0, 1.0])
        } else {
            (&ao, [0.0, 1.0])
        };
        let image = ctx.view_or_empty("image");
        let shown = f32::from(p.bool("show_occlusion") || ctx.texture("image").is_none());
        let u = Uniforms { q: [shown, 0.0, 0.0, 0.0], r: [vertical[0], vertical[1], blur_px, radius * 0.5], ..base };
        ctx.draw(&compose, &output.view, &u, &[&depth, &source.view, &image]);
        Ok(OpResult::Image)
    }
}

operator!("texture.ssao", Ssao);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};
    use std::time::Duration;

    /// Linear depth (near 1, far 11) of a valley: the center is the farthest, the sides rise
    /// towards the camera, so the two walls make a concave corner. Below `bottom`, a flat floor.
    fn valley(g: &mut History) -> NodeId {
        let s = add_node(g, "texture.shader");
        param(
            g,
            s,
            "code",
            ParamValue::Text(
                "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { let z = 7.0 - 5.0 * abs(2.0 * uv.x - 1.0); \
                 let d = (z - 1.0) / 10.0; return vec4<f32>(d, d, d, 1.0); }"
                    .into(),
            ),
        );
        s
    }

    fn ssao(g: &mut History, depth: NodeId) -> NodeId {
        let n = add_node(g, "texture.ssao");
        link(g, depth, n, "depth");
        param(g, n, "near", ParamValue::Float(1.0));
        param(g, n, "far", ParamValue::Float(11.0));
        param(g, n, "radius", ParamValue::Float(1.5));
        n
    }

    #[test]
    fn a_concave_corner_is_darker_than_the_walls() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let d = valley(&mut g);
        let n = ssao(&mut g, d);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_none(), "{:?}", e.error(n));
        let img = e.read_rgba8(n).unwrap();
        let (corner, wall) = (img.get_pixel(32, 18).0[0], img.get_pixel(12, 18).0[0]);
        assert!(corner + 20 < wall, "corner {corner}, wall {wall}");
        // A flat wall has no occlusion at all.
        assert!(wall > 235, "wall {wall}");
    }

    #[test]
    fn the_intensity_scales_the_darkening_and_zero_removes_it() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let d = valley(&mut g);
        let n = ssao(&mut g, d);
        param(&mut g, n, "intensity", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(32, 18).0[0], 255);
        param(&mut g, n, "intensity", ParamValue::Float(2.0));
        e.evaluate(g.graph(), 0.1, &[n]).unwrap();
        let strong = e.read_rgba8(n).unwrap().get_pixel(32, 18).0[0];
        param(&mut g, n, "intensity", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.2, &[n]).unwrap();
        let normal = e.read_rgba8(n).unwrap().get_pixel(32, 18).0[0];
        assert!(strong < normal && normal < 255, "{strong} {normal}");
    }

    #[test]
    fn the_occlusion_multiplies_the_image_unless_shown_alone() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let d = valley(&mut g);
        let n = ssao(&mut g, d);
        let red = add_node(&mut g, "texture.color");
        param(&mut g, red, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        link(&mut g, red, n, "image");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let p = e.read_rgba8(n).unwrap().get_pixel(32, 18).0;
        assert!(p[0] < 230 && p[0] > 0 && p[1] == 0 && p[2] == 0, "{p:?}");
        param(&mut g, n, "show_occlusion", ParamValue::Bool(true));
        e.evaluate(g.graph(), 0.1, &[n]).unwrap();
        let p = e.read_rgba8(n).unwrap().get_pixel(32, 18).0;
        assert!(p[0] == p[1] && p[1] == p[2], "{p:?}");
    }

    /// A Camera 3D with the given lens, linked to the `camera` input of an SSAO.
    fn camera(g: &mut History, n: NodeId, fov: f32, shift: [f32; 2]) {
        let c = add_node(g, "channels.camera3d");
        param(g, c, "fov", ParamValue::Float(fov));
        param(g, c, "shift_x", ParamValue::Float(shift[0]));
        param(g, c, "shift_y", ParamValue::Float(shift[1]));
        link(g, c, n, "camera");
    }

    /// Linked to a shifted camera, the SSAO reads the field and the shift of the camera, as it
    /// reads them set by hand: same values, same image. Its own parameters are then ignored.
    #[test]
    fn a_linked_camera_gives_the_image_of_the_same_values_set_by_hand() {
        let Some(mut e) = engine() else { return };
        let (fov, shift) = (60.0, [0.2, -0.3]);
        let mut g = History::new(Graph::new());
        let d = valley(&mut g);
        let linked = ssao(&mut g, d);
        camera(&mut g, linked, fov, shift);
        // Its own settings say otherwise: they must not be read.
        param(&mut g, linked, "fov", ParamValue::Float(20.0));
        let by_hand = ssao(&mut g, d);
        param(&mut g, by_hand, "fov", ParamValue::Float(fov));
        param(&mut g, by_hand, "shift_x", ParamValue::Float(shift[0]));
        param(&mut g, by_hand, "shift_y", ParamValue::Float(shift[1]));
        let unshifted = ssao(&mut g, d);
        param(&mut g, unshifted, "fov", ParamValue::Float(fov));
        e.evaluate(g.graph(), 0.0, &[linked, by_hand, unshifted]).unwrap();
        for n in [linked, by_hand, unshifted] {
            assert!(e.error(n).is_none(), "{:?}", e.error(n));
        }
        let (a, b) = (e.read_rgba8(linked).unwrap(), e.read_rgba8(by_hand).unwrap());
        assert!(a.as_raw() == b.as_raw(), "the linked camera gives another image than the same values by hand");
        // The shift is not a no-op here: without it, the occlusion differs.
        let c = e.read_rgba8(unshifted).unwrap();
        assert!(a.as_raw() != c.as_raw(), "the shift has no effect on this scene");
    }

    #[test]
    fn without_depth_the_node_reports_it() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.ssao");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }

    /// Cost of the node in UHD (3840x2160) through the GPU timestamps. Skipped without timestamp
    /// queries; the budget is not checked on a software adapter.
    #[test]
    fn ssao_cost_in_uhd() {
        let Some(mut e) = exclusive_engine() else { return };
        if !e.gpu_timing_available() {
            eprintln!("test skipped: GPU timing queries unavailable");
            return;
        }
        e.set_resolution(3840, 2160);
        let mut g = History::new(Graph::new());
        let d = valley(&mut g);
        let n = ssao(&mut g, d);
        let o = add_node(&mut g, "output.screen");
        link(&mut g, n, o, "input");
        for i in 0..30 {
            param(&mut g, n, "radius", ParamValue::Float(1.5 + i as f32 * 0.001));
            e.evaluate(g.graph(), 0.0, &[o]).unwrap();
            let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
        }
        e.evaluate(g.graph(), 0.0, &[o]).unwrap();
        let cost = e.gpu_cost(n).expect("ssao cost measured");
        eprintln!("texture.ssao in 3840x2160: {:.3} ms of GPU", cost.as_secs_f64() * 1000.0);
        if crate::headless::adapter_is_software() {
            eprintln!("budget not checked: software adapter");
            return;
        }
        // Same budget as the other UHD cost tests: one frame at 60 fps (laptop GPUs may run at a
        // power-saving clock).
        assert!(cost < Duration::from_millis(16), "ssao too slow in UHD: {cost:?}");
    }
}
