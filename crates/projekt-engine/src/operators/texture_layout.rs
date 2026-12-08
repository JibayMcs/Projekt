//! `texture.layout`: the linked inputs, in the order of their numbers, in the cells of a grid
//! filled row by row from the top left.
//!
//! A single pass binds [`MAX_CELLS`] textures; each output pixel finds its cell and samples the
//! texture of that cell. `margin` is the border around the grid and `gap` the space between two
//! cells, in output pixels. A picture shrunk by the layout is averaged over up to 4x4 taps.

use crate::{Context, OpResult, Operator, Uniforms, header, operator};

/// Cells of the largest grid (also the number of textures of the shader).
const MAX_CELLS: usize = 16;

const FRAGMENT: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.p = (columns, rows, margin, gap), u.q = background, u.r = (cells used, fit, 0, 0).
    let background = u.q;
    let grid = u.p.xy;
    let cell = (u.globals.yz - 2.0 * u.p.z - (grid - 1.0) * u.p.w) / grid;
    if (any(cell <= vec2<f32>(0.0))) {
        return background;
    }
    let local = in.pos.xy - u.p.z;
    let stride = cell + u.p.w;
    let at = floor(local / stride);
    let inside = local - at * stride;
    if (any(local < vec2<f32>(0.0)) || any(at >= grid) || any(inside >= cell)) {
        return background;
    }
    let index = i32(at.y * grid.x + at.x);
    if (index >= i32(u.r.x)) {
        return background;
    }
    let source = size_of(index);
    var drawn = cell;
    if (u.r.y < 1.5) {
        let ratio = cell / source;
        let scale = select(max(ratio.x, ratio.y), min(ratio.x, ratio.y), u.r.y > 0.5);
        drawn = source * scale;
    }
    let uv = (inside - cell * 0.5) / drawn + 0.5;
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0))) {
        return background;
    }
    let taps = vec2<i32>(clamp(ceil(source / drawn * 0.5), vec2<f32>(1.0), vec2<f32>(4.0)));
    // Premultiplied average, then composited over the background.
    var color = vec3<f32>(0.0);
    var alpha = 0.0;
    for (var j = 0; j < taps.y; j++) {
        for (var i = 0; i < taps.x; i++) {
            let offset = (vec2<f32>(f32(i), f32(j)) + 0.5) / vec2<f32>(taps) - 0.5;
            let c = sample_cell(index, uv + offset / drawn);
            color += c.rgb * c.a;
            alpha += c.a;
        }
    }
    let count = f32(taps.x * taps.y);
    color /= count;
    alpha /= count;
    let under = background.a * (1.0 - alpha);
    let total = alpha + under;
    return vec4<f32>((color + background.rgb * under) / max(total, 1e-6), total);
}
"#;

/// Names of the textures of the shader.
fn texture_names() -> Vec<String> {
    (0..MAX_CELLS).map(|i| format!("t{i}")).collect()
}

/// Whole WGSL module: header, the two functions that pick a texture by number, the fragment.
fn source() -> String {
    let names = texture_names();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let cases = |body: &dyn Fn(&str) -> String| {
        names.iter().enumerate().skip(1).map(|(i, n)| format!("case {i}: {{ return {}; }}\n", body(n))).collect::<String>()
    };
    let size = |n: &str| format!("vec2<f32>(textureDimensions({n}))");
    let sample = |n: &str| format!("textureSampleLevel({n}, smp, uv, 0.0)");
    format!(
        "{}\nfn size_of(i: i32) -> vec2<f32> {{\nswitch i {{\n{}default: {{ return {}; }}\n}}\n}}\n\
         fn sample_cell(i: i32, uv: vec2<f32>) -> vec4<f32> {{\nswitch i {{\n{}default: {{ return {}; }}\n}}\n}}\n{FRAGMENT}",
        header(&refs),
        cases(&size),
        size("t0"),
        cases(&sample),
        sample("t0"),
    )
}

/// Columns and rows of the grid of `count` cells; `columns` 0 chooses a grid close to a square.
fn grid(count: usize, columns: i32) -> (usize, usize) {
    let count = count.max(1);
    let columns = match usize::try_from(columns) {
        Ok(c) if c > 0 => c.min(MAX_CELLS),
        _ => (count as f32).sqrt().ceil() as usize,
    };
    (columns, count.div_ceil(columns))
}

#[derive(Default)]
struct Layout {
    /// Linked inputs left out because the grid is full.
    ignored: usize,
}

impl Operator for Layout {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let mut linked: Vec<(u32, &String)> =
            ctx.inputs.keys().filter_map(|port| Some((port.strip_prefix("input")?.parse().ok()?, port))).collect();
        linked.sort_unstable();
        self.ignored = linked.len().saturating_sub(MAX_CELLS);
        linked.truncate(MAX_CELLS);
        let mut views: Vec<wgpu::TextureView> = linked.iter().map(|(_, port)| ctx.view_or_empty(port)).collect();
        let count = views.len();
        // The empty port gives the empty texture.
        views.resize_with(MAX_CELLS, || ctx.view_or_empty(""));

        let (columns, rows) = grid(count, ctx.params.int("columns"));
        let uniforms = Uniforms {
            p: [columns as f32, rows as f32, ctx.params.float("margin").max(0.0), ctx.params.float("gap").max(0.0)],
            q: ctx.params.color("background"),
            r: [count as f32, ctx.params.int("fit").clamp(0, 2) as f32, 0.0, 0.0],
            globals: [ctx.time, output.width as f32, output.height as f32, ctx.dt],
            ..Default::default()
        };
        let names = texture_names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let pipeline = ctx.pipeline("texture.layout", &names, source)?;
        let refs: Vec<&wgpu::TextureView> = views.iter().collect();
        ctx.draw(&pipeline, &output.view, &uniforms, &refs);
        Ok(OpResult::Image)
    }

    fn info(&self) -> Option<String> {
        (self.ignored > 0).then(|| projekt_i18n::t!("node.texture.layout.info.ignored", count = self.ignored, max = MAX_CELLS))
    }
}

operator!("texture.layout", Layout);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
    const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
    const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
    const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
    const GREY: [f32; 4] = [0.2, 0.2, 0.2, 1.0];

    fn layout(g: &mut History, colors: &[[f32; 4]]) -> NodeId {
        let n = add_node(g, "texture.layout");
        for (i, color) in colors.iter().enumerate() {
            let c = add_node(g, "texture.color");
            param(g, c, "color", ParamValue::Color(*color));
            link(g, c, n, &format!("input{}", i + 1));
        }
        param(g, n, "background", ParamValue::Color(GREY));
        n
    }

    fn pixels(e: &mut crate::Engine, g: &History, n: NodeId) -> image::RgbaImage {
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        e.read_rgba8(n).unwrap()
    }

    fn check(img: &image::RgbaImage, x: u32, y: u32, color: [f32; 4]) {
        let expected = color.map(|c| (c * 255.0).round() as u8);
        let got = img.get_pixel(x, y).0;
        assert!((0..4).all(|i| approx_eq(got[i], expected[i])), "({x}, {y}): {got:?}, expected {expected:?}");
    }

    #[test]
    fn the_automatic_grid_is_close_to_a_square() {
        assert_eq!(grid(0, 0), (1, 1));
        assert_eq!(grid(2, 0), (2, 1));
        assert_eq!(grid(4, 0), (2, 2));
        assert_eq!(grid(5, 0), (3, 2));
        assert_eq!(grid(16, 0), (4, 4));
        assert_eq!(grid(5, 1), (1, 5));
        assert_eq!(grid(3, 8), (8, 1));
    }

    #[test]
    fn cells_are_filled_row_by_row() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        // Three inputs: a 2x2 grid whose last cell shows the background.
        let n = layout(&mut g, &[RED, GREEN, BLUE]);
        let img = pixels(&mut e, &g, n);
        check(&img, 16, 9, RED);
        check(&img, 48, 9, GREEN);
        check(&img, 16, 27, BLUE);
        check(&img, 48, 27, GREY);
        // One column: three rows of 12 pixels.
        param(&mut g, n, "columns", ParamValue::Int(1));
        let img = pixels(&mut e, &g, n);
        for (y, color) in [(5, RED), (17, GREEN), (30, BLUE)] {
            check(&img, 2, y, color);
            check(&img, 61, y, color);
        }
    }

    #[test]
    fn margin_and_gap_show_the_background() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = layout(&mut g, &[RED, GREEN]);
        // Two cells of 26x28: x in [4, 30) and [34, 60), y in [4, 32).
        param(&mut g, n, "margin", ParamValue::Float(4.0));
        param(&mut g, n, "gap", ParamValue::Float(4.0));
        let img = pixels(&mut e, &g, n);
        check(&img, 3, 18, GREY);
        check(&img, 4, 4, RED);
        check(&img, 29, 31, RED);
        check(&img, 30, 18, GREY);
        check(&img, 33, 18, GREY);
        check(&img, 34, 18, GREEN);
        check(&img, 59, 18, GREEN);
        check(&img, 60, 18, GREY);
        check(&img, 16, 32, GREY);
    }

    #[test]
    fn a_picture_is_contained_filled_or_stretched() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        // Two cells of 32x36 for 64x36 pictures.
        let n = layout(&mut g, &[WHITE, WHITE]);
        param(&mut g, n, "fit", ParamValue::Int(1));
        let img = pixels(&mut e, &g, n);
        // Contained: 32x18, from row 9 to row 27.
        check(&img, 16, 8, GREY);
        check(&img, 16, 9, WHITE);
        check(&img, 16, 26, WHITE);
        check(&img, 16, 27, GREY);
        for fit in [0, 2] {
            param(&mut g, n, "fit", ParamValue::Int(fit));
            let img = pixels(&mut e, &g, n);
            check(&img, 16, 1, WHITE);
            check(&img, 48, 34, WHITE);
        }
    }

    #[test]
    fn sixteen_inputs_fill_the_grid_and_the_next_ones_are_ignored() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let mut colors = vec![RED; 17];
        colors[15] = BLUE;
        let n = layout(&mut g, &colors);
        let img = pixels(&mut e, &g, n);
        check(&img, 8, 4, RED);
        check(&img, 56, 31, BLUE);
        assert!(e.info(n).is_some());
    }
}
