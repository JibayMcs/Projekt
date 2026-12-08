//! `geometry.text`: text in relief. The vector outlines of the font (.ttf / .otf, or the built-in
//! default font like `texture.text`) are flattened into contours, then extruded in depth with a
//! bevel. Accented French letters are glyphs of the default font. The outlines are also carried as
//! the node's shape, so that `geometry.sweep` can follow them.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::time::SystemTime;

use ab_glyph::{Font, FontArc, OutlineCurve, Point, PxScale, ScaleFont};

use super::geometry_common::{GeometryNode, Producer, nonneg_int};
use super::geometry_extrude::{ExtrudeParams, P2, extrude};
use crate::files::resolve_path;
use crate::geometry::{Contour, Geometry, Mesh, Shape};
use crate::{Context, Params, operator};

type FontKey = Option<(PathBuf, Option<(SystemTime, u64)>)>;

fn default_font() -> Result<FontArc, String> {
    FontArc::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).map_err(|e| e.to_string())
}

fn load_font(path: &std::path::Path) -> Result<FontArc, String> {
    let data = std::fs::read(path)
        .map_err(|e| projekt_i18n::t!("engine.text.font_unreadable", path = path.display(), e = e))?;
    FontArc::try_from_vec(data)
        .map_err(|e| projekt_i18n::t!("engine.text.font_unreadable", path = path.display(), e = e))
}

/// Checked on disk at most once per [`crate::files::STAMP_INTERVAL`].
fn fingerprint(path: &std::path::Path) -> Option<(SystemTime, u64)> {
    crate::files::stamp(path)
}

fn point(p: Point, k: f32, origin: P2) -> P2 {
    // Font units, Y up like the world.
    [origin[0] + p.x * k, origin[1] + p.y * k]
}

fn lerp(a: P2, b: P2, t: f32) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// Appends the flattened curve (without its first point, which is the end of the previous one).
fn flatten(curve: &OutlineCurve, k: f32, origin: P2, detail: u32, out: &mut Vec<P2>) {
    let p = |q: Point| point(q, k, origin);
    match curve {
        OutlineCurve::Line(_, b) => out.push(p(*b)),
        OutlineCurve::Quad(a, b, c) => {
            let (a, b, c) = (p(*a), p(*b), p(*c));
            for i in 1..=detail {
                let t = i as f32 / detail as f32;
                out.push(lerp(lerp(a, b, t), lerp(b, c, t), t));
            }
        }
        OutlineCurve::Cubic(a, b, c, d) => {
            let (a, b, c, d) = (p(*a), p(*b), p(*c), p(*d));
            for i in 1..=detail {
                let t = i as f32 / detail as f32;
                let (ab, bc, cd) = (lerp(a, b, t), lerp(b, c, t), lerp(c, d, t));
                out.push(lerp(lerp(ab, bc, t), lerp(bc, cd, t), t));
            }
        }
    }
}

/// Closed contours of one glyph placed at `origin` (baseline pen position), in world units.
fn glyph_contours(font: &FontArc, c: char, k: f32, origin: P2, detail: u32) -> Vec<Vec<P2>> {
    let Some(outline) = font.outline(font.glyph_id(c)) else { return Vec::new() };
    let start_of = |curve: &OutlineCurve| match curve {
        OutlineCurve::Line(a, _) | OutlineCurve::Quad(a, _, _) | OutlineCurve::Cubic(a, _, _, _) => *a,
    };
    let end_of = |curve: &OutlineCurve| match curve {
        OutlineCurve::Line(_, b) | OutlineCurve::Quad(_, _, b) | OutlineCurve::Cubic(_, _, _, b) => *b,
    };
    let near = |a: Point, b: Point| (a.x - b.x).abs() + (a.y - b.y).abs() < 1e-3;
    let mut contours: Vec<Vec<P2>> = Vec::new();
    let mut current: Vec<P2> = Vec::new();
    let mut first: Option<Point> = None;
    let mut last: Option<Point> = None;
    for curve in &outline.curves {
        let start = start_of(curve);
        if last.is_none_or(|l| !near(l, start)) {
            if current.len() >= 3 {
                contours.push(std::mem::take(&mut current));
            }
            current.clear();
            current.push(point(start, k, origin));
            first = Some(start);
        }
        flatten(curve, k, origin, detail, &mut current);
        let end = end_of(curve);
        last = Some(end);
        if first.is_some_and(|f| near(f, end)) {
            if current.len() >= 3 {
                contours.push(std::mem::take(&mut current));
            }
            current.clear();
            last = None;
        }
    }
    if current.len() >= 3 {
        contours.push(current);
    }
    contours
}

/// Lays out `text` and returns the contours of all its glyphs. Origin: first baseline, left
/// edge of the widest line (Y up, lines going down).
fn layout(font: &FontArc, text: &str, size: f32, spacing: f32, align: i32, detail: u32) -> Vec<Vec<P2>> {
    let scaled = font.as_scaled(PxScale::from(size));
    let k = size / font.height_unscaled();
    let line_height = (scaled.ascent() - scaled.descent() + scaled.line_gap()) * spacing;
    let text = text.replace('\r', "").replace('\t', "    ");
    let lines: Vec<&str> = text.split('\n').collect();
    let advance = |line: &str| {
        let mut x = 0.0;
        let mut previous = None;
        for c in line.chars() {
            let id = scaled.glyph_id(c);
            if let Some(p) = previous {
                x += scaled.kern(p, id);
            }
            x += scaled.h_advance(id);
            previous = Some(id);
        }
        x
    };
    let widths: Vec<f32> = lines.iter().map(|l| advance(l)).collect();
    let widest = widths.iter().cloned().fold(0.0, f32::max);
    let mut contours = Vec::new();
    for (row, line) in lines.iter().enumerate() {
        let mut x = (widest - widths[row]) * match align { 0 => 0.0, 2 => 1.0, _ => 0.5 };
        let y = -(row as f32) * line_height;
        let mut previous = None;
        for c in line.chars() {
            let id = scaled.glyph_id(c);
            if let Some(p) = previous {
                x += scaled.kern(p, id);
            }
            contours.extend(glyph_contours(font, c, k, [x, y], detail));
            x += scaled.h_advance(id);
            previous = Some(id);
        }
    }
    contours
}

#[derive(Default)]
struct Text {
    font_key: FontKey,
    font: Option<FontArc>,
}

impl Text {
    fn font_key(params: &Params<'_>, project_folder: Option<&std::path::Path>) -> FontKey {
        let file = params.text("font");
        if file.trim().is_empty() {
            return None;
        }
        let path = resolve_path(&file, project_folder);
        let print = fingerprint(&path);
        Some((path, print))
    }
}

impl Producer for Text {
    /// The font file is hot-reloaded: its date and size are part of the cache key.
    fn external_signature(&self, params: &Params<'_>, project_folder: Option<&std::path::Path>) -> u64 {
        let mut h = DefaultHasher::new();
        Self::font_key(params, project_folder).hash(&mut h);
        h.finish()
    }

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let key = Self::font_key(&ctx.params, ctx.project_folder);
        if self.font.is_none() || self.font_key != key {
            self.font = Some(match &key {
                None => default_font()?,
                Some((path, _)) => load_font(path)?,
            });
            self.font_key = key;
        }
        let font = self.font.as_ref().expect("font loaded above");
        let p = &ctx.params;
        let text = p.text("text");
        let mut contours = layout(font, &text, p.float("size"), p.float("line_spacing"), p.int("align"), nonneg_int(p, "curve_detail").max(1));
        if contours.is_empty() {
            // Blank text: nothing to draw, not an error.
            return Ok(Geometry::from_mesh(Mesh::new(Vec::new(), Vec::new())));
        }
        if p.bool("center") {
            let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
            for q in contours.iter().flatten() {
                for k in 0..2 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
            }
            let c = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
            for q in contours.iter_mut().flatten() {
                *q = [q[0] - c[0], q[1] - c[1]];
            }
        }
        let params = ExtrudeParams {
            depth: p.float("depth"),
            bevel: p.float("bevel"),
            bevel_segments: nonneg_int(p, "bevel_segments").max(1),
            smooth_cos: 40f32.to_radians().cos(),
        };
        let mesh = extrude(&contours, &params)?;
        let shape = Shape {
            contours: contours.iter().map(|c| Contour { points: c.iter().map(|q| [q[0], q[1], 0.0]).collect(), closed: true }).collect(),
        };
        Ok(Geometry::from_mesh(mesh).with_shape(shape))
    }
}

operator!("geometry.text", GeometryNode<Text>);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use super::super::geometry_extrude::tests::{assert_sound, bounds, inward_triangles};
    use super::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    fn mesh_of(text: &str) -> Mesh {
        let font = default_font().unwrap();
        let contours = layout(&font, text, 1.0, 1.0, 1, 6);
        assert!(!contours.is_empty(), "no contour for {text:?}");
        extrude(&contours, &ExtrudeParams { depth: 0.2, bevel: 0.02, bevel_segments: 2, smooth_cos: 40f32.to_radians().cos() }).unwrap()
    }

    #[test]
    fn letters_stand_upright_on_the_baseline() {
        let font = default_font().unwrap();
        let contours = layout(&font, "I", 1.0, 1.0, 1, 4);
        let (lo, hi) = contours.iter().flatten().fold((f32::MAX, f32::MIN), |(l, h), q| (l.min(q[1]), h.max(q[1])));
        assert!(lo.abs() < 0.02, "baseline at {lo}");
        assert!(hi > 0.4 && hi < 1.0, "cap height {hi}");
    }

    #[test]
    fn letters_with_holes_have_several_contours() {
        let font = default_font().unwrap();
        assert_eq!(layout(&font, "O", 1.0, 1.0, 1, 4).len(), 2);
        assert_eq!(layout(&font, "I", 1.0, 1.0, 1, 4).len(), 1);
    }

    #[test]
    fn accented_text_is_extruded_soundly() {
        let m = mesh_of("Éléphant à Noël, œuf çà où ï ê û");
        assert_sound(&m);
        // Font outlines have tiny edges shorter than the bevel, where a few bevel triangles can
        // fold over: well under 1% of the mesh.
        assert!(inward_triangles(&m) * 100 < m.triangle_count(), "{} folded triangles", inward_triangles(&m));
        let (lo, hi) = bounds(&m);
        assert!((lo[2] + 0.1).abs() < 1e-4 && (hi[2] - 0.1).abs() < 1e-4);
    }

    #[test]
    fn an_accent_adds_geometry_above_the_letter() {
        let (plain, accent) = (mesh_of("E"), mesh_of("É"));
        assert!(accent.vertices.len() > plain.vertices.len());
        assert!(bounds(&accent).1[1] > bounds(&plain).1[1] + 0.05);
    }

    #[test]
    fn node_builds_text_with_accents_and_renders() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.text");
        param(&mut g, n, "text", ParamValue::Text("Été\nçà".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let geometry = e.geometry(n).expect("geometry");
        assert!(geometry.vertex_count() > 100);
        assert!(geometry.shape.as_ref().is_some_and(|s| s.contours.len() >= 6));
        assert!(preview_drawn(&e, n));
        param(&mut g, n, "text", ParamValue::Text("  ".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
    }

    #[test]
    fn unreadable_font_is_an_error_of_the_node() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.text");
        param(&mut g, n, "font", ParamValue::Text("/nonexistent/font.ttf".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
