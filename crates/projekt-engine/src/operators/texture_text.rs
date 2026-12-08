//! `texture.text`: multiline text rasterized on the CPU (ab_glyph), then drawn from a GPU
//! texture with outline and shadow.
//!
//! The text block is rasterized once into a tight bitmap (red = glyph coverage, green =
//! coverage dilated by the outline) and kept as long as the text, the font, the size, the
//! spacing, the alignment, the outline width and the output size stay the same. Moving or
//! recoloring the text only redraws the GPU pass.

use std::path::PathBuf;
use std::time::SystemTime;

use ab_glyph::{Font, FontArc, PxScale, ScaleFont, point};

use crate::files::resolve_path;
use crate::{Context, OpResult, Operator, Uniforms, header, operator};

const FRAGMENT: &str = r#"
// u.p = (block origin x, y in output pixels, 0, 0); u.q = (shadow offset x, y in pixels,
// outline on, 0); u.r = fill color; u.s = outline color; u.t = shadow color.
fn glyph_at(l: vec2<i32>) -> vec2<f32> {
    let dim = vec2<i32>(textureDimensions(glyphs));
    if (l.x < 0 || l.y < 0 || l.x >= dim.x || l.y >= dim.y) {
        return vec2<f32>(0.0);
    }
    return textureLoad(glyphs, l, 0).xy;
}

fn over(dst: vec4<f32>, src: vec4<f32>) -> vec4<f32> {
    let a = src.a + dst.a * (1.0 - src.a);
    if (a <= 0.0) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>((src.rgb * src.a + dst.rgb * dst.a * (1.0 - src.a)) / a, a);
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let pix = vec2<i32>(floor(in.uv * u.globals.yz));
    let l = pix - vec2<i32>(i32(round(u.p.x)), i32(round(u.p.y)));
    let off = vec2<i32>(i32(round(u.q.x)), i32(round(u.q.y)));
    var out = vec4<f32>(0.0);
    let sh = glyph_at(l - off);
    out = over(out, vec4<f32>(u.t.rgb, sh.y * u.t.a));
    let g = glyph_at(l);
    if (u.q.z > 0.5) {
        out = over(out, vec4<f32>(u.s.rgb, g.y * u.s.a));
    }
    out = over(out, vec4<f32>(u.r.rgb, g.x * u.r.a));
    return out;
}
"#;

/// Text laid out and rasterized: `width` x `height` RGBA8 (R fill, G fill + outline).
struct Block {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

/// Everything the bitmap depends on.
#[derive(Clone, PartialEq)]
struct BlockKey {
    text: String,
    font: Option<(PathBuf, Option<(SystemTime, u64)>)>,
    size: u32,
    spacing: u32,
    align: i32,
    outline: u32,
    antialiasing: bool,
    output: (u32, u32),
}

struct Cached {
    key: BlockKey,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}

/// Text rendering shared by `texture.text` and `texture.subtitles`: font, bitmap cache and the
/// GPU pass.
#[derive(Default)]
pub(crate) struct TextPainter {
    font_key: Option<(PathBuf, Option<(SystemTime, u64)>)>,
    font: Option<FontArc>,
    cached: Option<Cached>,
}

#[derive(Default)]
struct Text {
    painter: TextPainter,
}

fn default_font() -> Result<FontArc, String> {
    FontArc::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).map_err(|e| e.to_string())
}

fn load_font(path: &std::path::Path) -> Result<FontArc, String> {
    let data = std::fs::read(path)
        .map_err(|e| projekt_i18n::t!("engine.text.font_unreadable", path = path.display(), e = e))?;
    FontArc::try_from_vec(data)
        .map_err(|e| projekt_i18n::t!("engine.text.font_unreadable", path = path.display(), e = e))
}

fn fingerprint(path: &std::path::Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Lays out `text` with `font` at `px` pixels and rasterizes it, `pad` pixels of margin
/// around it (room for the outline). `None` when there is nothing to draw.
#[allow(clippy::too_many_arguments)]
fn rasterize(
    font: &FontArc,
    text: &str,
    px: f32,
    spacing: f32,
    align: i32,
    antialiasing: bool,
    outline: f32,
    max_dim: u32,
) -> Result<Option<Block>, String> {
    let scale = PxScale::from(px);
    let scaled = font.as_scaled(scale);
    let line_height = (scaled.ascent() - scaled.descent() + scaled.line_gap()) * spacing;
    let text = text.replace('\r', "").replace('\t', "    ");
    let lines: Vec<&str> = text.split('\n').collect();

    // Width of each line, kerning included.
    let widths: Vec<f32> = lines
        .iter()
        .map(|line| {
            let mut x = 0.0;
            let mut prev = None;
            for c in line.chars() {
                let id = scaled.glyph_id(c);
                if let Some(p) = prev {
                    x += scaled.kern(p, id);
                }
                x += scaled.h_advance(id);
                prev = Some(id);
            }
            x
        })
        .collect();
    let text_width = widths.iter().cloned().fold(0.0, f32::max);
    let text_height = (scaled.ascent() - scaled.descent()) + line_height * (lines.len() - 1) as f32;
    if text_width <= 0.0 && lines.iter().all(|l| l.trim().is_empty()) {
        return Ok(None);
    }
    let pad = outline.ceil() as u32 + 2;
    let width = text_width.ceil() as u32 + 2 * pad;
    let height = text_height.ceil() as u32 + 2 * pad;
    if width > max_dim || height > max_dim {
        return Err(projekt_i18n::t!("engine.text.too_large", width = width, height = height, max = max_dim));
    }
    let mut fill = vec![0u8; (width * height) as usize];
    for (i, line) in lines.iter().enumerate() {
        let x0 = pad as f32
            + match align {
                0 => 0.0,
                2 => text_width - widths[i],
                _ => (text_width - widths[i]) * 0.5,
            };
        let baseline = pad as f32 + scaled.ascent() + line_height * i as f32;
        let mut x = x0;
        let mut prev = None;
        for c in line.chars() {
            let id = scaled.glyph_id(c);
            if let Some(p) = prev {
                x += scaled.kern(p, id);
            }
            if let Some(glyph) = font.outline_glyph(id.with_scale_and_position(scale, point(x, baseline))) {
                let b = glyph.px_bounds();
                glyph.draw(|gx, gy, cov| {
                    let ix = b.min.x as i32 + gx as i32;
                    let iy = b.min.y as i32 + gy as i32;
                    if ix >= 0 && iy >= 0 && (ix as u32) < width && (iy as u32) < height {
                        let v = (cov.clamp(0.0, 1.0) * 255.0).round() as u32;
                        let cell = &mut fill[(iy as u32 * width + ix as u32) as usize];
                        *cell = (*cell as u32 + v).min(255) as u8;
                    }
                });
            }
            x += scaled.h_advance(id);
            prev = Some(id);
        }
    }
    if !antialiasing {
        for v in &mut fill {
            *v = if *v >= 128 { 255 } else { 0 };
        }
    }
    let ring = dilate(&fill, width, height, outline, antialiasing);
    let mut pixels = Vec::with_capacity(fill.len() * 4);
    for (f, r) in fill.iter().zip(&ring) {
        pixels.extend_from_slice(&[*f, *r, 0, 0]);
    }
    Ok(Some(Block { width, height, pixels }))
}

/// Coverage grown by `radius` pixels (a disk stamped on every boundary pixel).
fn dilate(src: &[u8], width: u32, height: u32, radius: f32, antialiasing: bool) -> Vec<u8> {
    let mut out = src.to_vec();
    if radius <= 0.0 {
        return out;
    }
    let reach = radius.ceil() as i32 + 1;
    let mut kernel = Vec::new();
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            let w = if antialiasing { (radius + 0.5 - d).clamp(0.0, 1.0) } else { (d <= radius) as u8 as f32 };
            if w > 0.0 {
                kernel.push((dx, dy, w));
            }
        }
    }
    let (w, h) = (width as i32, height as i32);
    let at = |x: i32, y: i32| -> u8 { if x < 0 || y < 0 || x >= w || y >= h { 0 } else { src[(y * w + x) as usize] } };
    for y in 0..h {
        for x in 0..w {
            let v = src[(y * w + x) as usize];
            // Only the boundary matters: the inside is covered by the stamps of the edge.
            if v == 0 || (v == 255 && at(x - 1, y) == 255 && at(x + 1, y) == 255 && at(x, y - 1) == 255 && at(x, y + 1) == 255) {
                continue;
            }
            for &(dx, dy, k) in &kernel {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let cell = &mut out[(ny * w + nx) as usize];
                let s = (v as f32 * k).round() as u8;
                if s > *cell {
                    *cell = s;
                }
            }
        }
    }
    out
}

impl TextPainter {
    /// Draws `text` into the output texture with the style parameters of `texture.text` (`font`,
    /// `size`, `line_spacing`, `align`, `position`, `color`, `outline_*`, `shadow_*`,
    /// `antialiasing`), every color alpha multiplied by `opacity`. Empty text clears the output.
    /// The bitmap is kept from one call to the next while nothing it depends on changes.
    pub(crate) fn paint(&mut self, ctx: &mut Context<'_>, text: &str, opacity: f32) -> Result<(), String> {
        let output = ctx.output_texture()?;
        if text.trim().is_empty() {
            self.cached = None;
            ctx.clear(&output.view, [0.0; 4]);
            return Ok(());
        }

        // Font: the file (hot-reloaded when it changes) or the built-in one.
        let file = ctx.params.text("font");
        let font_key = if file.trim().is_empty() {
            None
        } else {
            let path = resolve_path(&file, ctx.project_folder);
            let print = fingerprint(&path);
            Some((path, print))
        };
        if self.font.is_none() || self.font_key != font_key {
            let font = match &font_key {
                None => default_font()?,
                Some((path, _)) => load_font(path)?,
            };
            self.font = Some(font);
            self.font_key = font_key.clone();
        }

        let p = &ctx.params;
        let px = (p.float("size") * output.height as f32).max(1.0);
        let spacing = p.float("line_spacing");
        let align = p.int("align");
        let outline = (p.float("outline_width") * output.height as f32).max(0.0);
        let antialiasing = p.bool("antialiasing");
        let key = BlockKey {
            text: text.to_string(),
            font: font_key,
            size: px.to_bits(),
            spacing: spacing.to_bits(),
            align,
            outline: outline.to_bits(),
            antialiasing,
            output: (output.width, output.height),
        };
        if self.cached.as_ref().is_none_or(|c| c.key != key) {
            let max = ctx.device.limits().max_texture_dimension_2d;
            let font = self.font.as_ref().expect("font loaded above");
            let Some(block) = rasterize(font, text, px, spacing, align, antialiasing, outline, max)? else {
                self.cached = None;
                ctx.clear(&output.view, [0.0; 4]);
                return Ok(());
            };
            let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.text"),
                size: wgpu::Extent3d { width: block.width, height: block.height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            ctx.queue.write_texture(
                texture.as_image_copy(),
                &block.pixels,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * block.width), rows_per_image: Some(block.height) },
                wgpu::Extent3d { width: block.width, height: block.height, depth_or_array_layers: 1 },
            );
            let view = texture.create_view(&Default::default());
            self.cached = Some(Cached { key, _texture: texture, view, width: block.width, height: block.height });
        }
        let Some(cached) = &self.cached else {
            ctx.clear(&output.view, [0.0; 4]);
            return Ok(());
        };

        let pipeline = ctx.pipeline("texture.text", &["glyphs"], || format!("{}{}", header(&["glyphs"]), FRAGMENT))?;
        let pos = ctx.params.vec2("position");
        let origin_x = (pos[0] * output.width as f32 - cached.width as f32 * 0.5).round();
        let origin_y = (pos[1] * output.height as f32 - cached.height as f32 * 0.5).round();
        let shadow = ctx.params.vec2("shadow_offset");
        let faded = |mut c: [f32; 4]| {
            c[3] *= opacity;
            c
        };
        let u = Uniforms {
            p: [origin_x, origin_y, 0.0, 0.0],
            q: [
                (shadow[0] * output.height as f32).round(),
                (shadow[1] * output.height as f32).round(),
                if outline > 0.0 { 1.0 } else { 0.0 },
                0.0,
            ],
            r: faded(ctx.params.color("color")),
            s: faded(ctx.params.color("outline_color")),
            t: faded(ctx.params.color("shadow_color")),
            globals: [ctx.time, output.width as f32, output.height as f32, 0.0],
            ..Default::default()
        };
        ctx.draw(&pipeline, &output.view, &u, &[&cached.view]);
        Ok(())
    }
}

impl Operator for Text {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let text = ctx.params.text("text");
        self.painter.paint(ctx, &text, 1.0)?;
        Ok(OpResult::Image)
    }
}

operator!("texture.text", Text);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn default_font_has_every_french_accent() {
        let font = default_font().unwrap();
        for c in "àâäéèêëîïôöùûüÿçœæÀÂÄÉÈÊËÎÏÔÖÙÛÜŸÇŒÆ«»’€".chars() {
            assert_ne!(font.glyph_id(c).0, 0, "missing glyph {c}");
        }
    }

    fn render(e: &mut crate::Engine, g: &mut History, n: projekt_graph::NodeId, text: &str) -> image::RgbaImage {
        param(g, n, "text", ParamValue::Text(text.into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        e.read_rgba8(n).unwrap()
    }

    /// Rows (top to bottom) holding at least one visible pixel.
    fn inked_rows(img: &image::RgbaImage) -> Vec<u32> {
        (0..img.height()).filter(|&y| (0..img.width()).any(|x| img.get_pixel(x, y).0[3] > 40)).collect()
    }

    #[test]
    fn accented_capital_draws_above_the_plain_letter() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(128, 128);
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.text");
        param(&mut g, n, "size", ParamValue::Float(0.5));
        let plain = inked_rows(&render(&mut e, &mut g, n, "E"));
        let accent = inked_rows(&render(&mut e, &mut g, n, "É"));
        assert!(!plain.is_empty());
        assert!(accent.first().unwrap() < plain.first().unwrap(), "plain {plain:?}, accent {accent:?}");
        assert_eq!(accent.last(), plain.last());
        // Every accent of a sentence leaves ink.
        let all = render(&mut e, &mut g, n, "àéîôù çœ");
        assert!(!inked_rows(&all).is_empty());
    }

    #[test]
    fn text_is_centered_and_follows_position_without_new_raster() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(128, 128);
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.text");
        param(&mut g, n, "size", ParamValue::Float(0.4));
        let img = render(&mut e, &mut g, n, "I");
        let cols = |img: &image::RgbaImage| -> Vec<u32> {
            (0..img.width()).filter(|&x| (0..img.height()).any(|y| img.get_pixel(x, y).0[3] > 40)).collect()
        };
        let c = cols(&img);
        let middle = (c[0] + c[c.len() - 1]) as f32 / 2.0;
        assert!((middle - 64.0).abs() < 6.0, "middle {middle}");
        param(&mut g, n, "position", ParamValue::Vec2([0.25, 0.5]));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let moved = cols(&e.read_rgba8(n).unwrap());
        assert!(moved[moved.len() - 1] < 50, "moved {moved:?}");
    }

    #[test]
    fn multiline_outline_and_shadow() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(128, 128);
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.text");
        param(&mut g, n, "size", ParamValue::Float(0.2));
        let one = inked_rows(&render(&mut e, &mut g, n, "H"));
        let two = inked_rows(&render(&mut e, &mut g, n, "H\nH"));
        assert!(two.len() > one.len() * 3 / 2);
        // Outline: the text covers more pixels.
        let plain = render(&mut e, &mut g, n, "H").pixels().filter(|p| p.0[3] > 128).count();
        param(&mut g, n, "outline_width", ParamValue::Float(0.03));
        param(&mut g, n, "outline_color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        let outlined = render(&mut e, &mut g, n, "H");
        assert!(outlined.pixels().filter(|p| p.0[3] > 128).count() > plain);
        assert!(outlined.pixels().any(|p| p.0[0] > 200 && p.0[1] < 60 && p.0[3] > 200));
        // Shadow: ink appears where there was none.
        param(&mut g, n, "outline_width", ParamValue::Float(0.0));
        param(&mut g, n, "shadow_color", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
        param(&mut g, n, "shadow_offset", ParamValue::Vec2([0.08, 0.08]));
        let shadowed = render(&mut e, &mut g, n, "H");
        assert!(shadowed.pixels().any(|p| p.0[2] > 200 && p.0[0] < 60 && p.0[3] > 200));
    }

    #[test]
    fn missing_font_file_is_an_error_and_empty_text_is_clear() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.text");
        param(&mut g, n, "font", ParamValue::Text("/nonexistent/font.ttf".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
        param(&mut g, n, "font", ParamValue::Text(String::new()));
        param(&mut g, n, "text", ParamValue::Text(String::new()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert!(e.read_rgba8(n).unwrap().pixels().all(|p| p.0[3] == 0));
    }
}
