//! `texture.lidar`: point cloud laid over the depth of `depth`. A sweep line travels over
//! the image from top to bottom: each point is revealed when the line passes over it, stays
//! visible for `persistence` seconds, then fades out. Optional measurement noise, color by
//! depth or by texture, same camera as the relief.

use super::scene_3d::{self, FIELDS, BINDINGS};
use crate::gpu_state::GpuState;
use crate::bindings::Binding;
use crate::render3d::{Target3d, Render3dConfig, Draw};
use crate::{Context, Operator, Params, OpResult, operator};

const BODY: &str = r#"
struct Output {
    @builtin(position) pos: vec4<f32>,
    @location(0) out_color: vec4<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Output {
    let n = u32(u.a.x);
    let m = u32(u.a.y);
    let point = i / 6u;
    let g = vec2<u32>(point % n, point / n);
    let s = square_corner(i % 6u);
    let uv = vec2<f32>(g) / vec2<f32>(f32(n - 1u), f32(m - 1u));

    // Sweep: the head travels over the image (uv.y) at `c.w` passes per second. A point revealed
    // by the head stays visible for `d.x` seconds, then fades out. Without sweep: all visible.
    let speed = u.c.w;
    var fade = 1.0;
    if speed > 0.0 {
        let age = fract(fract(u.b.w * speed) - uv.y);
        let seconds = age / speed;
        fade = 1.0 - smoothstep(0.0, max(u.d.x, 0.001), seconds);
    }
    if fade <= 0.0 {
        // Faded-out point: vertex outside the frame, it is not rasterized.
        return Output(vec4<f32>(2.0, 2.0, 2.0, 1.0), vec4<f32>(0.0));
    }

    // Measurement noise: pseudo-random offset, renewed 30 times per second.
    var p = position(uv);
    if u.c.z > 0.0 {
        let seed = (g.x + g.y * n) * 3u + u32(max(floor(u.b.w * 30.0), 0.0)) * 2654435761u;
        let j = vec3<f32>(noise(seed), noise(seed + 1u), noise(seed + 2u)) - 0.5;
        p = p + j * 2.0 * u.c.z * u.a.w;
    }

    var clip = u.vp * vec4<f32>(p, 1.0);
    clip = vec4<f32>(clip.xy + s * u.b.z / u.c.xy * clip.w, clip.zw);

    var base: vec3<f32>;
    if u.d.y < 0.5 {
        base = mix(u.far.rgb, u.near.rgb, height(uv));
    } else {
        base = textureSampleLevel(color, smp, image_coord(uv), 0.0).rgb;
    }
    return Output(clip, vec4<f32>(mix(u.background.rgb, base, fade), 1.0));
}

@fragment
fn fs(e: Output) -> @location(0) vec4<f32> {
    return e.out_color;
}
"#;

#[derive(Default)]
struct Lidar {
    state: GpuState,
}

impl Operator for Lidar {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        // The sweep and the camera change every frame.
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let (l, h) = (output.width, output.height);
        let depth_view = ctx
            .texture("depth")
            .ok_or_else(|| projekt_i18n::t!("engine.texture.depth_input_unlinked"))?
            .view
            .clone();
        let color_view = ctx
            .texture("color")
            .map_or_else(|| depth_view.clone(), |t| t.view.clone());
        let (n, m) = scene_3d::grid(ctx);
        let vp = scene_3d::camera(ctx, l as f32 / h as f32).view_projection();
        let background = ctx.params.color("background");
        let fields: [[f32; 4]; FIELDS] = [
            [
                n as f32,
                m as f32,
                ctx.params.float("relief"),
                ctx.params.float("size"),
            ],
            [
                ctx.params.int("shape") as f32,
                0.0,
                ctx.params.float("point_size"),
                ctx.time,
            ],
            [
                l as f32,
                h as f32,
                ctx.params.float("noise"),
                ctx.params.float("sweep"),
            ],
            [
                ctx.params.float("persistence"),
                ctx.params.int("color_source").clamp(0, 1) as f32,
                0.0,
                0.0,
            ],
            background,
            ctx.params.color("near"),
            ctx.params.color("far"),
        ];
        let buffer = scene_3d::buffer(&vp, &fields);
        let mut config = Render3dConfig::new(ctx.output_format());
        config.bindings = BINDINGS.to_vec();
        let pipeline = ctx.pipeline_3d("texture.lidar", &config, || scene_3d::source(BODY))?;
        let (depth, _) = self.state.depth(ctx.device, "lidar", l, h);
        let sampler = ctx.sampler().clone();
        ctx.draw_3d(
            &pipeline,
            &Target3d {
                color: &output.view,
                depth: Some(&depth.view),
                background,
            },
            &[
                Binding::Uniform(bytemuck::cast_slice(&buffer[..])),
                Binding::Texture(&depth_view),
                Binding::Texture(&color_view),
                Binding::Sampler(&sampler),
            ],
            &Draw {
                vertices: &[],
                indices: None,
                vertex_count: n * m * 6,
                instance_count: 1,
            },
        );
        Ok(OpResult::Image)
    }
}

operator!("texture.lidar", Lidar);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    /// Lit (non black) pixels of a lidar image.
    fn points(img: &image::RgbaImage) -> Vec<bool> {
        img.pixels().map(|p| p.0 != [0, 0, 0, 255]).collect()
    }

    /// The sweep line reveals different points depending on its position: at t = 0 the head
    /// is at the top of the image, at t = 0.5 s it is in the middle, and the points fade out
    /// after the persistence (0.2 s), so the two images do not have the same lit points.
    #[test]
    fn the_sweep_reveals_points_according_to_its_position() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let d = add_node(&mut g, "texture.gradient");
        let l = add_node(&mut g, "texture.lidar");
        link(&mut g, d, l, "depth");
        param(&mut g, l, "sweep", ParamValue::Float(1.0));
        param(&mut g, l, "persistence", ParamValue::Float(0.2));
        e.evaluate(g.graph(), 0.0, &[l]).unwrap();
        assert!(e.error(l).is_none(), "{:?}", e.error(l));
        let start = points(&e.read_rgba8(l).unwrap());
        e.evaluate(g.graph(), 0.5, &[l]).unwrap();
        let middle = points(&e.read_rgba8(l).unwrap());
        assert!(start.iter().any(|&p| p), "no point at t = 0");
        assert!(middle.iter().any(|&p| p), "no point at t = 0.5");
        assert_ne!(start, middle, "the sweep changes nothing");
    }
}
