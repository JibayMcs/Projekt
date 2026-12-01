//! `texture.tile`: the input repeated in a grid of `columns` x `rows` tiles. Each row can be
//! shifted (`row_offset`, in tile widths), every tile can be mirrored in turn (`mirror`), and
//! the content of each tile can be rotated (`rotation`).

use crate::{Context, Fullscreen, Uniforms, fullscreen};

struct Tile;

impl Fullscreen for Tile {
    const INPUTS: &'static [&'static str] = &["input"];
    // u.p = (row offset in tile widths, rotation in radians); u.q = (columns, rows, mirror).
    // u.globals.y / .z = width / height: the rotation is computed in pixels, so tiles keep
    // their shape.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let cols = max(u.q.x, 1.0);
    let rows = max(u.q.y, 1.0);
    var p = vec2<f32>(in.uv.x * cols, in.uv.y * rows);
    let row = floor(p.y);
    // Each row is shifted by a fraction of a tile width.
    p.x = p.x + row * u.p.x;
    let cell = floor(p);
    var f = fract(p);
    if (u.q.z > 0.5) {
        // Alternate mirror: odd columns flip horizontally, odd rows flip vertically.
        if (i32(cell.x) % 2 != 0) { f.x = 1.0 - f.x; }
        if (i32(cell.y) % 2 != 0) { f.y = 1.0 - f.y; }
    }
    // Rotate the content of the tile around its centre.
    let tile_px = vec2<f32>(u.globals.y / cols, u.globals.z / rows);
    let c = cos(u.p.y);
    let s = sin(u.p.y);
    let q = (f - vec2<f32>(0.5)) * tile_px;
    let r = vec2<f32>(c * q.x - s * q.y, s * q.x + c * q.y);
    let src = r / tile_px + vec2<f32>(0.5);
    return textureSampleLevel(input, smp, fract(src), 0.0);
}
"#;

    fn uniforms(ctx: &Context<'_>) -> Uniforms {
        let p = &ctx.params;
        Uniforms {
            p: [p.float("row_offset"), p.float("rotation").to_radians(), 0.0, 0.0],
            q: [p.int("columns") as f32, p.int("rows") as f32, p.int("mirror") as f32, 0.0],
            ..Default::default()
        }
    }
}

fullscreen!("texture.tile", Tile);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn tile(g: &mut History, columns: i32, rows: i32, mirror: i32) -> projekt_graph::NodeId {
        let source = add_node(g, "texture.gradient");
        let n = add_node(g, "texture.tile");
        link(g, source, n, "input");
        param(g, n, "columns", ParamValue::Int(columns));
        param(g, n, "rows", ParamValue::Int(rows));
        param(g, n, "mirror", ParamValue::Int(mirror));
        n
    }

    /// Two columns: the right half repeats the left half exactly.
    #[test]
    fn the_input_repeats_in_each_tile() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = tile(&mut g, 2, 1, 0);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_none(), "{:?}", e.error(n));
        let img = e.read_rgba8(n).unwrap();
        for y in 0..36 {
            for x in 0..32 {
                let (a, b) = (img.get_pixel(x, y).0, img.get_pixel(x + 32, y).0);
                assert!(a.iter().zip(b).all(|(p, q)| approx_eq(*p, q)), "{x},{y}: {a:?} != {b:?}");
            }
        }
    }

    /// With the alternate mirror, the odd tile shows its tile in reverse.
    #[test]
    fn alternate_mirror_reverses_the_odd_tile() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = tile(&mut g, 2, 1, 1);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let img = e.read_rgba8(n).unwrap();
        for y in 0..36 {
            for k in 0..32 {
                let (a, b) = (img.get_pixel(32 + k, y).0, img.get_pixel(31 - k, y).0);
                assert!(a.iter().zip(b).all(|(p, q)| approx_eq(*p, q)), "{k},{y}: {a:?} != {b:?}");
            }
        }
    }

    #[test]
    fn an_unconnected_input_is_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.tile");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
