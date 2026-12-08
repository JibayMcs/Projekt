//! `texture.relief3d`: N x M vertex grid displaced in depth by the luminance of `depth`,
//! textured by `color` (or by `depth` if not linked). The vertices are generated in the
//! shader from `vertex_index`: no vertex buffer to manage.
//! Rendering: lit surface (triangles), wireframe (edges) or points (squares).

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
    let mode = u32(u.b.y);
    var g = vec2<u32>(0u, 0u);
    var s = vec2<f32>(0.0, 0.0);
    if mode == 0u {
        let cell = i / 6u;
        g = vec2<u32>(cell % (n - 1u), cell / (n - 1u)) + triangle_corner(i % 6u);
    } else if mode == 1u {
        let cell = i / 8u;
        g = vec2<u32>(cell % (n - 1u), cell / (n - 1u)) + edge_corner(i % 8u);
    } else {
        let point = i / 6u;
        g = vec2<u32>(point % n, point / n);
        s = square_corner(i % 6u);
    }
    let uv = vec2<f32>(g) / vec2<f32>(f32(n - 1u), f32(m - 1u));
    var clip = u.vp * vec4<f32>(position(uv), 1.0);
    if mode == 2u {
        // Point: square sized in pixels, offset in screen space after the projection.
        clip = vec4<f32>(clip.xy + s * u.b.z / u.c.xy * clip.w, clip.zw);
    }
    var rgb = textureSampleLevel(color, smp, image_coord(uv), 0.0).rgb;
    if mode == 0u {
        let light_dir = normalize(vec3<f32>(0.4, 1.0, 0.3));
        rgb = rgb * (0.3 + 0.7 * abs(dot(normal(uv), light_dir)));
    }
    return Output(clip, vec4<f32>(rgb, 1.0));
}

@fragment
fn fs(e: Output) -> @location(0) vec4<f32> {
    return e.out_color;
}
"#;

#[derive(Default)]
struct Relief3d {
    state: GpuState,
}

impl Operator for Relief3d {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        // Recomputed every frame: the camera can rotate and be driven by channels.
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
        let mode = ctx.params.int("mode").clamp(0, 2) as u32;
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
                mode as f32,
                ctx.params.float("point_size"),
                ctx.time,
            ],
            [l as f32, h as f32, 0.0, 0.0],
            [0.0; 4],
            background,
            [0.0; 4],
            [0.0; 4],
        ];
        let buffer = scene_3d::buffer(&vp, &fields);
        let cells = (n - 1) * (m - 1);
        let (key, vertex_count) = match mode {
            0 => ("texture.relief3d.surface", cells * 6),
            1 => ("texture.relief3d.wire", cells * 8),
            _ => ("texture.relief3d.points", n * m * 6),
        };
        let mut config = Render3dConfig::new(ctx.output_format());
        if mode == 1 {
            config.topology = wgpu::PrimitiveTopology::LineList;
        }
        config.bindings = BINDINGS.to_vec();
        let pipeline = ctx.pipeline_3d(key, &config, || scene_3d::source(BODY))?;
        let (depth, _) = self.state.depth(ctx.device, "relief", l, h);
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
                vertex_count,
                instance_count: 1,
            },
        );
        Ok(OpResult::Image)
    }
}

operator!("texture.relief3d", Relief3d);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};
    use std::collections::HashSet;

    /// A black to white gradient, visible relief: several tints and not a plain background.
    #[test]
    fn a_gradient_gives_a_visible_relief() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let d = add_node(&mut g, "texture.gradient");
        let r = add_node(&mut g, "texture.relief3d");
        link(&mut g, d, r, "depth");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert!(e.error(r).is_none(), "{:?}", e.error(r));
        let img = e.read_rgba8(r).unwrap();
        let tints: HashSet<[u8; 4]> = img.pixels().map(|p| p.0).collect();
        assert!(tints.len() > 8, "only {} tints", tints.len());
        assert!(img.pixels().any(|p| p.0 != [0, 0, 0, 255]), "uniform image");
    }

    /// Relief 3D and Lidar follow the roll, from their parameter or from the 3D Camera.
    #[test]
    fn the_roll_turns_the_relief_and_the_lidar() {
        let Some(mut e) = engine() else { return };
        for kind in ["texture.relief3d", "texture.lidar"] {
            let mut g = History::new(Graph::new());
            let d = add_node(&mut g, "texture.gradient");
            let n = add_node(&mut g, kind);
            link(&mut g, d, n, "depth");
            let cam = add_node(&mut g, "channels.camera3d");
            let direct = add_node(&mut g, kind);
            link(&mut g, d, direct, "depth");
            link(&mut g, cam, n, "camera");
            e.evaluate(g.graph(), 0.0, &[n, direct]).unwrap();
            let level = e.read_rgba8(direct).unwrap();
            assert_eq!(e.read_rgba8(n).unwrap(), level, "{kind}: no roll");
            param(&mut g, cam, "roll", ParamValue::Float(90.0));
            param(&mut g, direct, "roll", ParamValue::Float(90.0));
            e.evaluate(g.graph(), 0.0, &[n, direct]).unwrap();
            let rolled = e.read_rgba8(direct).unwrap();
            assert_ne!(rolled, level, "{kind}: the roll turns the image");
            assert_eq!(e.read_rgba8(n).unwrap(), rolled, "{kind}: channel and parameter agree");
        }
    }

    /// The 3D Camera channels replace the relief's camera parameters: a camera set to 90
    /// degrees through a channel gives the same image as a relief set to 90 degrees.
    #[test]
    fn camera_driven_by_channel_replaces_the_parameters() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let d = add_node(&mut g, "texture.gradient");
        let cam = add_node(&mut g, "channels.camera3d");
        param(&mut g, cam, "azimuth", ParamValue::Float(90.0));
        let linked = add_node(&mut g, "texture.relief3d");
        link(&mut g, d, linked, "depth");
        link(&mut g, cam, linked, "camera");
        e.evaluate(g.graph(), 0.0, &[linked]).unwrap();
        let via_channel = e.read_rgba8(linked).unwrap();

        let Some(mut other) = engine() else { return };
        let mut h = History::new(Graph::new());
        let d2 = add_node(&mut h, "texture.gradient");
        let direct = add_node(&mut h, "texture.relief3d");
        link(&mut h, d2, direct, "depth");
        param(&mut h, direct, "azimuth", ParamValue::Float(90.0));
        other.evaluate(h.graph(), 0.0, &[direct]).unwrap();
        assert_eq!(via_channel.as_raw(), other.read_rgba8(direct).unwrap().as_raw());
    }
}
