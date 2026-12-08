//! `geometry.points_color`: recolors point clouds, mesh vertices (the triangles are kept) and
//! Gaussian splats (see [`points::recolor`]).
//!
//! The source color of a point comes from a gradient over a measure of its position (height,
//! distance to a point, position along an axis), from a solid color, or from a texture projected
//! along an axis over the bounds of the geometry. It is blended with the original color
//! (replace, multiply, add), then mixed in by `mix` times its own alpha. The `alpha` parameter
//! multiplies the alpha of the points (the opacity of the splats).
//!
//! Outside the texture mode the node does not repaint the points itself: it appends a
//! [`Deformer::Color`] to its input (see [`crate::deform`]), with an automatic gradient range
//! measured on a fixed sample of the received points once their deformers are applied (see
//! [`sampled_extent`]). The texture mode outputs a recolored geometry, baked on the CPU.
//!
//! Everything lives in the local space of the mesh. The texture is read back asynchronously,
//! reduced to [`MAX_READBACK`] pixels: the geometry lags by a frame or two, and keeps its
//! original colors until the first image arrives. A new image only recomputes the geometry if
//! its pixels changed.

use std::rc::Rc;

use super::geometry_common::{GeometryNode, Producer};
use crate::deform::{BlendMode, ColorBlend, ColorDeform, ColorSource, Deformer, Measure, extent, sampled_extent};
use crate::geometry::Geometry;
use crate::points::{self, PointRef};
use crate::share::readback::Readback;
use crate::share::{Frame, PixelLayout};
use crate::{Context, Params, operator};

#[cfg(test)]
use crate::deform::{gradient, normalized};

/// Largest side, in pixels, of the image read back from the `texture` input.
const MAX_READBACK: u32 = 512;

/// Values of the `mode` parameter (0 is the height).
const DISTANCE: i32 = 1;
const AXIS: i32 = 2;
const SOLID: i32 = 3;
const TEXTURE: i32 = 4;

/// Values of the `blend` parameter (0 replaces).
const MULTIPLY: i32 = 1;
const ADD: i32 = 2;

#[derive(Debug, Clone, PartialEq)]
enum Source {
    Gradient {
        measure: Measure,
        /// `(position, color)`, sorted by position.
        stops: Vec<(f32, [f32; 4])>,
        /// Manual `(min, max)`; `None`: the extreme values of the points.
        range: Option<(f32, f32)>,
    },
    Solid([f32; 4]),
    /// Projection along the axis 0 (X), 1 (Y) or 2 (Z).
    Texture { axis: usize },
}

#[derive(Debug, Clone, PartialEq)]
struct Paint {
    source: Source,
    blend: i32,
    mix: f32,
    alpha: f32,
    clear_view_dependent: bool,
}

impl Paint {
    fn from_params(p: &Params<'_>) -> Self {
        let gradient = |measure| {
            let count = p.int("count").clamp(2, 4);
            let mut stops: Vec<(f32, [f32; 4])> =
                (1..=count).map(|k| (p.float(&format!("position_{k}")), p.color(&format!("color_{k}")))).collect();
            stops.sort_by(|a, b| a.0.total_cmp(&b.0));
            let range = (!p.bool("auto_range")).then(|| (p.float("range_min"), p.float("range_max")));
            Source::Gradient { measure, stops, range }
        };
        let source = match p.int("mode") {
            DISTANCE => gradient(Measure::Distance(p.vec3("point"))),
            AXIS => gradient(Measure::Along(unit(p.vec3("direction")))),
            SOLID => Source::Solid(p.color("color")),
            TEXTURE => Source::Texture { axis: p.int("projection_axis").clamp(0, 2) as usize },
            _ => gradient(Measure::Height),
        };
        Self {
            source,
            blend: p.int("blend"),
            mix: p.float("mix").clamp(0.0, 1.0),
            alpha: p.float("alpha").clamp(0.0, 1.0),
            clear_view_dependent: p.bool("clear_view_dependent"),
        }
    }

    fn blending(&self) -> ColorBlend {
        let mode = match self.blend {
            MULTIPLY => BlendMode::Multiply,
            ADD => BlendMode::Add,
            _ => BlendMode::Replace,
        };
        ColorBlend { mode, mix: self.mix, alpha: self.alpha }
    }

    /// The deformer of a gradient or solid paint (`None` for the texture mode, which is
    /// applied on the CPU). `auto_range` measures an automatic gradient range.
    fn deformer(&self, auto_range: impl FnOnce(&Measure) -> (f32, f32)) -> Option<ColorDeform> {
        let source = match &self.source {
            Source::Solid(c) => ColorSource::Solid(*c),
            Source::Gradient { measure, stops, range } => {
                ColorSource::gradient(*measure, stops, range.unwrap_or_else(|| auto_range(measure)))
            }
            Source::Texture { .. } => return None,
        };
        Some(ColorDeform { source, blend: self.blending(), clear_view_dependent: self.clear_view_dependent })
    }
}

/// Recolors `g` on the CPU. `image` is the projected texture (RGBA), used by the texture mode
/// only; without it that mode leaves the colors as they are. For the other modes this is the
/// bake of the deformer the node appends (automatic range measured as the node does it).
fn paint(g: &Geometry, paint: &Paint, image: Option<&Frame>) -> Geometry {
    if let Some(d) = paint.deformer(|measure| sampled_extent(g, |p| measure.of(p))) {
        return d.apply(g);
    }
    let Source::Texture { axis } = paint.source else { unreachable!("only the texture mode has no deformer") };
    let blending = paint.blending();
    let run = |source: &(dyn Fn(&PointRef) -> Option<[f32; 4]> + Sync)| {
        points::recolor(g, paint.clear_view_dependent, |p| blending.apply(p.color, source(p)))
    };
    match image.filter(|f| f.width > 0 && f.height > 0 && f.complete()) {
        Some(image) => {
            let bounds: [(f32, f32); 3] = std::array::from_fn(|k| extent(g, |p| p[k]));
            run(&|p| Some(sample(image, projected_uv(axis, p.position, &bounds))))
        }
        None if paint.alpha < 1.0 => run(&|_| None),
        None => unchanged(g),
    }
}

/// `g` itself, sharing its mesh and splats.
fn unchanged(g: &Geometry) -> Geometry {
    let mut out = g.with_other_instances(g.instances.clone());
    out.shape = g.shape.clone();
    out
}

/// Output of the node outside the texture mode: the input with one more deformer, sharing its
/// points (the triangles and the outline are kept). O(1) in the number of points: the automatic
/// range is measured on a fixed sample (see [`sampled_extent`]).
fn color_output(input: &Rc<Geometry>, d: ColorDeform) -> Geometry {
    let mut out = input.with_deformer(input.mesh.clone(), Deformer::Color(d));
    out.shape = input.shape.clone();
    out
}

/// Image coordinates (origin at the top left) of a point projected along `axis` over `bounds`.
/// The image reads the right way round seen from the positive side of the axis (from above for
/// Y, with -Z at the top).
fn projected_uv(axis: usize, p: [f32; 3], bounds: &[(f32, f32); 3]) -> [f32; 2] {
    let at = |k: usize| {
        let (lo, hi) = bounds[k];
        if hi > lo { ((p[k] - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.5 }
    };
    match axis {
        0 => [1.0 - at(2), 1.0 - at(1)],
        1 => [at(0), at(2)],
        _ => [at(0), 1.0 - at(1)],
    }
}

/// Bilinear sample of an RGBA image, edges clamped.
fn sample(image: &Frame, uv: [f32; 2]) -> [f32; 4] {
    let axis = |u: f32, size: u32| {
        let x = (u * size as f32 - 0.5).clamp(0.0, (size - 1) as f32);
        let x0 = x.floor() as usize;
        (x0, (x0 + 1).min(size as usize - 1), x - x0 as f32)
    };
    let (x0, x1, fx) = axis(uv[0], image.width);
    let (y0, y1, fy) = axis(uv[1], image.height);
    let texel = |x: usize, y: usize, c: usize| f32::from(image.data[(y * image.width as usize + x) * 4 + c]) / 255.0;
    std::array::from_fn(|c| {
        let top = texel(x0, y0, c) + (texel(x1, y0, c) - texel(x0, y0, c)) * fx;
        let bottom = texel(x0, y1, c) + (texel(x1, y1, c) - texel(x0, y1, c)) * fx;
        top + (bottom - top) * fy
    })
}

/// Size of the image read back: the input size, shrunk to fit in [`MAX_READBACK`] pixels.
fn readback_size(width: u32, height: u32) -> (u32, u32) {
    let largest = width.max(height).max(1);
    if largest <= MAX_READBACK {
        return (width.max(1), height.max(1));
    }
    let side = |v: u32| ((u64::from(v) * u64::from(MAX_READBACK) + u64::from(largest) / 2) / u64::from(largest)).max(1) as u32;
    (side(width), side(height))
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Unit vector along `v` (up for a zero vector).
fn unit(v: [f32; 3]) -> [f32; 3] {
    let n = length(v);
    if n > 1e-12 { v.map(|x| x / n) } else { [0.0, 1.0, 0.0] }
}

#[derive(Default)]
struct PointsColor {
    readback: Readback,
    /// Last image read back from the `texture` input.
    image: Option<Frame>,
    /// Bumped each time `image` changes.
    revision: u64,
}

impl Producer for PointsColor {
    const INPUTS: &'static [&'static str] = &["input"];

    fn update(&mut self, ctx: &mut Context<'_>) -> Result<(), String> {
        let source = ctx.texture("texture").map(|t| (t.view.clone(), readback_size(t.width, t.height)));
        let Some((view, size)) = source.filter(|_| ctx.params.int("mode") == TEXTURE) else {
            // Not projecting: the copies in flight and the last image are forgotten.
            self.readback = Readback::default();
            if self.image.take().is_some() {
                self.revision += 1;
            }
            return Ok(());
        };
        if let Some(frame) = self.readback.collect(ctx.device)
            && self.image.as_ref() != Some(&frame)
        {
            self.image = Some(frame);
            self.revision += 1;
        }
        self.readback.encode(ctx, &view, size, PixelLayout::Rgba)?;
        Ok(())
    }

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let p = Paint::from_params(&ctx.params);
        let deferred = ctx.geometry_deferred("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        if let Some(d) = p.deformer(|measure| sampled_extent(deferred, |q| measure.of(q))) {
            return Ok(color_output(deferred, d));
        }
        let input = ctx.geometry("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        Ok(paint(input, &p, self.image.as_ref()))
    }

    fn key(&self, _ctx: &Context<'_>) -> u64 {
        self.revision
    }

    /// Projecting a texture: its readback arrives frames after it is asked, and the texture can
    /// change at any time, so the node follows it on every frame.
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.int("mode") == TEXTURE
    }
}

operator!("geometry.points_color", GeometryNode<PointsColor>);

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::deform::{SCATTER_RANDOM, Scatter};
    use crate::geometry::{Mesh, Vertex, cube};
    use crate::splats::SplatCloud;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
    const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
    const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
    const GRAY: [f32; 4] = [0.5, 0.5, 0.5, 0.8];

    /// Corners of a square in the XY plane, bottom first, and its center.
    const POINTS: [[f32; 3]; 5] = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [-1.0, 1.0, 0.0], [1.0, 1.0, 0.0], [0.0, 0.0, 0.0]];

    fn vertices() -> Vec<Vertex> {
        POINTS.iter().map(|&position| Vertex { position, ..Default::default() }).collect()
    }

    fn cloud() -> Geometry {
        Geometry::from_mesh(Mesh::points(vertices(), Some(vec![GRAY; 5])))
    }

    fn mesh() -> Geometry {
        Geometry::from_mesh(Mesh::new(vertices(), vec![0, 1, 2, 2, 1, 3]).with_colors(Some(vec![GRAY; 5])))
    }

    fn splats() -> Geometry {
        let mut s = SplatCloud::new(1);
        for p in POINTS {
            s.push(p, [0.1; 3], [1.0, 0.0, 0.0, 0.0], 0.8, [0.0; 3], &[0.25; 9]);
        }
        Geometry::from_splats(s)
    }

    fn with(source: Source) -> Paint {
        Paint { source, blend: 0, mix: 1.0, alpha: 1.0, clear_view_dependent: true }
    }

    fn ramp(measure: Measure) -> Paint {
        with(Source::Gradient { measure, stops: vec![(0.0, BLUE), (1.0, RED)], range: None })
    }

    fn close(a: [f32; 4], b: [f32; 4]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3)
    }

    /// Colors given by `p` on the points, checked to be the same on a mesh (which keeps its
    /// triangles) and on splats.
    fn painted(p: &Paint, image: Option<&Frame>) -> Vec<[f32; 4]> {
        let on_cloud = paint(&cloud(), p, image);
        assert!(on_cloud.mesh.is_point_cloud());
        let on_mesh = paint(&mesh(), p, image);
        assert_eq!(on_mesh.mesh.indices, mesh().mesh.indices);
        let colors = points::colors(&on_cloud);
        assert_eq!(points::colors(&on_mesh), colors);
        // The splats start from another original color: compared only when it is fully replaced.
        let on_splats = paint(&splats(), p, image);
        assert_eq!(points::positions(&on_splats), POINTS);
        if p.blend == 0 && p.mix == 1.0 {
            for (s, c) in points::colors(&on_splats).iter().zip(&colors) {
                assert!(close([s[0], s[1], s[2], 0.0], [c[0], c[1], c[2], 0.0]), "{s:?} {c:?}");
            }
        }
        colors
    }

    /// Checks the RGB of each point; the alpha stays the original one.
    fn expect(colors: &[[f32; 4]], expected: [[f32; 4]; 5]) {
        for (i, (c, e)) in colors.iter().zip(expected).enumerate() {
            assert!(close(*c, [e[0], e[1], e[2], 0.8]), "point {i}: {c:?} != {e:?}");
        }
    }

    const PURPLE: [f32; 4] = [0.5, 0.0, 0.5, 1.0];

    #[test]
    fn height_distance_and_axis_gradients() {
        expect(&painted(&ramp(Measure::Height), None), [BLUE, BLUE, RED, RED, PURPLE]);
        // The center is the closest point, the corners the farthest ones.
        expect(&painted(&ramp(Measure::Distance([0.0; 3])), None), [RED, RED, RED, RED, BLUE]);
        expect(&painted(&ramp(Measure::Along([1.0, 0.0, 0.0])), None), [BLUE, RED, BLUE, RED, PURPLE]);
    }

    #[test]
    fn manual_range_and_stops() {
        let stops = vec![(0.0, BLUE), (0.5, GREEN), (1.0, RED)];
        let p = with(Source::Gradient { measure: Measure::Height, stops: stops.clone(), range: Some((0.0, 2.0)) });
        expect(&painted(&p, None), [BLUE, BLUE, GREEN, GREEN, BLUE]);
        // A reversed range reverses the gradient.
        let p = with(Source::Gradient { measure: Measure::Height, stops: stops.clone(), range: Some((1.0, -1.0)) });
        expect(&painted(&p, None), [RED, RED, BLUE, BLUE, GREEN]);
        // Beyond the end stops, the end colors; two stops at the same place make a hard step.
        let inner = [(0.25, BLUE), (0.5, BLUE), (0.5, RED), (0.75, GREEN)];
        assert_eq!(gradient(&inner, 0.0), BLUE);
        assert_eq!(gradient(&inner, 0.499), BLUE);
        assert_eq!(gradient(&inner, 0.5), RED);
        assert_eq!(gradient(&inner, 1.0), GREEN);
        // A flat cloud has an empty height range.
        assert_eq!((normalized(2.0, 2.0, 2.0), normalized(3.0, 2.0, 2.0)), (0.0, 1.0));
    }

    #[test]
    fn blends_mix_and_alpha() {
        let solid = |blend, mix| Paint { blend, mix, ..with(Source::Solid([0.4, 1.0, 0.0, 1.0])) };
        let first = |p: &Paint| painted(p, None)[0];
        assert!(close(first(&solid(0, 1.0)), [0.4, 1.0, 0.0, 0.8]));
        assert!(close(first(&solid(MULTIPLY, 1.0)), [0.2, 0.5, 0.0, 0.8]));
        assert!(close(first(&solid(ADD, 1.0)), [0.9, 1.0, 0.5, 0.8]));
        assert!(close(first(&solid(0, 0.5)), [0.45, 0.75, 0.25, 0.8]));
        assert!(close(first(&solid(0, 0.0)), GRAY));
        // The alpha of the source color weighs the mix.
        let translucent = paint(&cloud(), &with(Source::Solid([0.4, 1.0, 0.0, 0.5])), None);
        assert!(close(translucent.mesh.color(0), [0.45, 0.75, 0.25, 0.8]));
        let faded = Paint { alpha: 0.5, ..solid(0, 1.0) };
        assert!((painted(&faded, None)[0][3] - 0.4).abs() < 1e-6);
        assert!((paint(&splats(), &faded, None).splats.unwrap().opacities[0] - 0.4).abs() < 1e-6);
    }

    #[test]
    fn view_dependent_terms_of_splats() {
        let g = splats();
        let rest = |g: &Geometry| g.splats.as_ref().unwrap().rest.clone();
        let p = with(Source::Solid(RED));
        let cleared = paint(&g, &p, None);
        assert!(rest(&cleared).iter().all(|&v| v == 0.0));
        let kept = paint(&g, &Paint { clear_view_dependent: false, ..p.clone() }, None);
        assert_eq!(rest(&kept), rest(&g));
        assert!(close(points::colors(&kept)[0], [1.0, 0.0, 0.0, 0.8]));
        // Without recoloring, nothing is cleared.
        let untouched = paint(&g, &Paint { mix: 0.0, ..p }, None);
        assert_eq!((rest(&untouched), &untouched.splats.unwrap().dc), (rest(&g), &g.splats.as_ref().unwrap().dc));
    }

    #[test]
    fn texture_projection() {
        // 2x2: red, green on top; blue, white below.
        let data = vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];
        let image = Frame { width: 2, height: 2, layout: PixelLayout::Rgba, opaque: false, data };
        let p = with(Source::Texture { axis: 2 });
        let white = [1.0; 4];
        let mean = [0.5, 0.5, 0.5, 1.0];
        expect(&painted(&p, Some(&image)), [BLUE, white, RED, GREEN, mean]);
        let bounds = [(0.0, 2.0); 3];
        assert_eq!(projected_uv(0, [0.0, 2.0, 2.0], &bounds), [0.0, 0.0]);
        assert_eq!(projected_uv(1, [2.0, 0.0, 0.0], &bounds), [1.0, 0.0]);
        // A flat axis samples the middle.
        assert_eq!(projected_uv(2, [0.0; 3], &[(0.0, 0.0); 3]), [0.5, 0.5]);
        // Without an image, the geometry is passed through.
        let g = splats();
        let waiting = paint(&g, &p, None);
        assert!(Rc::ptr_eq(&waiting.mesh, &g.mesh));
        assert!(Rc::ptr_eq(waiting.splats.as_ref().unwrap(), g.splats.as_ref().unwrap()));
    }

    #[test]
    fn the_node_appends_a_deformer_whose_bake_equals_the_paint() {
        let blended = Paint { blend: MULTIPLY, mix: 0.5, alpha: 0.5, ..with(Source::Solid([0.4, 1.0, 0.0, 1.0])) };
        let manual = with(Source::Gradient { measure: Measure::Height, stops: vec![(0.0, BLUE), (1.0, RED)], range: Some((0.0, 2.0)) });
        for input in [cloud(), mesh(), splats()].map(Rc::new) {
            for p in [ramp(Measure::Height), ramp(Measure::Distance([0.5; 3])), blended.clone(), manual.clone()] {
                let d = p.deformer(|m| sampled_extent(&input, |q| m.of(q))).unwrap();
                let out = Rc::new(color_output(&input, d));
                assert!(Rc::ptr_eq(&out.mesh, &input.mesh), "the points are shared");
                assert_eq!(out.deformers.len(), 1);
                let (baked, direct) = (out.baked(), paint(&input, &p, None));
                assert_eq!(baked.mesh.indices, input.mesh.indices);
                assert_eq!(points::colors(&baked), points::colors(&direct));
                assert_eq!(baked.splats, direct.splats);
            }
        }
        let input = Rc::new(cloud());
        assert_eq!(sampled_extent(&input, |q| Measure::Height.of(q)), (-1.0, 1.0));
        assert_eq!(sampled_extent(&input, |q| Measure::Along([1.0, 0.0, 0.0]).of(q)), (-1.0, 1.0));
        assert!(with(Source::Texture { axis: 1 }).deformer(|_| unreachable!()).is_none());
    }

    #[test]
    fn automatic_range_is_measured_on_the_deformed_points() {
        let raw = Rc::new(cloud());
        let scatter = Scatter {
            amount: 1.0,
            distance: 2.0,
            mode: SCATTER_RANDOM,
            center: [0.0; 3],
            axis: [0.0, 1.0, 0.0],
            turbulence: 0.0,
            turbulence_scale: 1.0,
            delay: 0.0,
            spread: 0.0,
            seed: 7,
            gravity: 0.0,
            shrink: 0.0,
            fade: 0.0,
        };
        let moved = Rc::new(raw.with_deformer(raw.mesh.clone(), Deformer::Scatter(scatter)));
        let height = |g: &Geometry| sampled_extent(g, |q| Measure::Height.of(q));
        let range = height(&moved);
        // The 5 points are all sampled: the range is the one of their deformed positions.
        let baked = moved.baked();
        assert_eq!(range, extent(&baked, |q| Measure::Height.of(q)));
        assert_ne!(range, height(&raw), "the scatter moves the points away from the input range");
        let d = ramp(Measure::Height).deformer(|m| sampled_extent(&moved, |q| m.of(q))).unwrap();
        assert_eq!(d.source, ColorSource::gradient(Measure::Height, &[(0.0, BLUE), (1.0, RED)], range));
    }

    #[test]
    fn readback_is_limited_to_512_pixels() {
        assert_eq!(readback_size(1920, 1080), (512, 288));
        assert_eq!(readback_size(100, 4000), (13, 512));
        assert_eq!(readback_size(64, 36), (64, 36));
        assert_eq!(readback_size(8192, 1), (512, 1));
    }

    #[test]
    fn mesh_keeps_triangles_and_gets_colors() {
        let g = Geometry::from_mesh(cube([1.0; 3], 1));
        let out = paint(&g, &ramp(Measure::Height), None);
        assert_eq!(out.mesh.indices, g.mesh.indices);
        assert_eq!(out.mesh.vertex_colors().unwrap().len(), g.vertex_count());
    }

    #[test]
    fn the_node_projects_a_texture_through_the_async_readback() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "geometry.cube");
        let color = add_node(&mut g, "texture.color");
        param(&mut g, color, "color", ParamValue::Color(GREEN));
        let n = add_node(&mut g, "geometry.points_color");
        link(&mut g, source, n, "input");
        param(&mut g, n, "mode", ParamValue::Int(TEXTURE));
        // Without a texture: original colors.
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert!(e.geometry(n).unwrap().mesh.colors.is_none());
        link(&mut g, color, n, "texture");
        let mut frame = 0;
        let mut wait = |e: &mut crate::Engine, g: &History, expected: [f32; 4]| {
            for _ in 0..200 {
                frame += 1;
                e.evaluate(g.graph(), frame as f32 / 60.0, &[n]).unwrap();
                assert_eq!(e.error(n), None);
                if close(e.geometry(n).unwrap().mesh.color(0), expected) {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            panic!("the texture never reached the colors");
        };
        wait(&mut e, &g, GREEN);
        // The same image does not recompute the geometry.
        let first = e.geometry(n).unwrap().clone();
        for frame in 0..10 {
            e.evaluate(g.graph(), 10.0 + frame as f32, &[n]).unwrap();
        }
        assert!(Rc::ptr_eq(&first, e.geometry(n).unwrap()));
        param(&mut g, color, "color", ParamValue::Color(BLUE));
        wait(&mut e, &g, BLUE);
        unlink(&mut g, color, n, "texture");
        e.evaluate(g.graph(), 100.0, &[n]).unwrap();
        assert!(e.geometry(n).unwrap().mesh.colors.is_none());
    }
}
