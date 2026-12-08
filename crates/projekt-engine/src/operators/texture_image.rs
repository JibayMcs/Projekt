//! `texture.image`: a PNG, JPEG or WebP image read from a file, or a Radiance HDR (`.hdr`) or
//! OpenEXR (`.exr`) high dynamic range image.
//!
//! The 8-bit images are uploaded as they are (Rgba8Unorm). The floating point images (HDR, EXR)
//! keep their values above 1 in an Rgba16Float texture (clamped to the largest half float, non
//! finite values set to 0): drawn into a Rgba16Float output (the default), they can light a 3D
//! scene through the `environment` input of `texture.render3d`.
//!
//! A relative path is resolved from the project file's folder. The file is watched: if it
//! changes (date or size), the image is hot-reloaded. If the reload fails (file still being
//! written...), the previous image stays displayed, the error is carried by the node and a
//! new change of the file restarts the read.

use std::path::PathBuf;
use std::time::SystemTime;

use crate::files::{Fit, WGSL_FIT, resolve_path};
use crate::{Context, Operator, Params, OpResult, header, Uniforms, operator};

const FRAGMENT: &str = r#"
// u.p = (scale x, scale y, 0, 0)
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let c = source_uv(in.uv, u.p.xy);
    if (!in_source(c)) {
        return vec4<f32>(0.0);
    }
    return textureSampleLevel(image, smp, c, 0.0);
}
"#;

struct Loaded {
    /// Kept alongside its view (the view alone is enough for reading, the texture owns it).
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
    /// Floating point image (HDR, EXR).
    hdr: bool,
}

#[derive(Default)]
struct Image {
    path: Option<PathBuf>,
    /// Date and size of the file at the last read attempt.
    seen: Option<(SystemTime, u64)>,
    loaded: Option<Loaded>,
    /// Error of the last read (the previous image stays in use).
    failure: Option<String>,
    /// What was drawn last: nothing to redo as long as it does not change.
    drawn: Option<Draw>,
}

#[derive(PartialEq)]
struct Draw {
    output: wgpu::Texture,
    scale: [u32; 2],
}

/// Bits of the half float nearest to `v`, clamped to the finite range (an HDR sun can exceed it),
/// 0 for a non finite value.
fn half_float(v: f32) -> u16 {
    crate::splat_render::f32_to_f16(if v.is_finite() { v } else { 0.0 })
}

/// Checked on disk at most once per [`crate::files::STAMP_INTERVAL`].
fn fingerprint(path: &std::path::Path) -> Option<(SystemTime, u64)> {
    crate::files::stamp(path)
}

impl Image {
    fn load(&mut self, ctx: &Context<'_>, path: &std::path::Path) -> Result<(), String> {
        let decoded = image::open(path).map_err(|e| projekt_i18n::t!("engine.image.read_failed", path = path.display(), e = e))?;
        let hdr = matches!(decoded, image::DynamicImage::ImageRgb32F(_) | image::DynamicImage::ImageRgba32F(_));
        let (l, h) = (decoded.width(), decoded.height());
        let max = ctx.device.limits().max_texture_dimension_2d;
        if l > max || h > max {
            return Err(projekt_i18n::t!("engine.image.too_large", width = l, height = h, max = max));
        }
        // Values as-is, without sRGB conversion (like the whole engine).
        let (format, bytes, texel) = if hdr {
            let halves: Vec<u16> = decoded.to_rgba32f().into_raw().into_iter().map(half_float).collect();
            (wgpu::TextureFormat::Rgba16Float, bytemuck::cast_slice::<u16, u8>(&halves).to_vec(), 8)
        } else {
            (wgpu::TextureFormat::Rgba8Unorm, decoded.to_rgba8().into_raw(), 4)
        };
        let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("projekt.image"),
            size: wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        ctx.queue.write_texture(
            texture.as_image_copy(),
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(texel * l), rows_per_image: Some(h) },
            wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
        );
        let view = texture.create_view(&Default::default());
        self.loaded = Some(Loaded { _texture: texture, view, width: l, height: h, hdr });
        Ok(())
    }
}

impl Operator for Image {
    /// The file is watched: a change of its date or size evaluates the node again (the check is
    /// spaced out, see [`crate::files::stamp`]).
    fn external_signature(&self, params: &Params<'_>, project_folder: Option<&std::path::Path>) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let file = params.text("file");
        if file.trim().is_empty() {
            return 0;
        }
        let mut h = DefaultHasher::new();
        fingerprint(&resolve_path(&file, project_folder)).hash(&mut h);
        h.finish()
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let file = ctx.params.text("file");
        if file.trim().is_empty() {
            self.path = None;
            self.loaded = None;
            self.failure = None;
            ctx.clear(&output.view, [0.0; 4]);
            self.drawn = None;
            return Ok(OpResult::Image);
        }
        let path = resolve_path(&file, ctx.project_folder);
        let mut reloaded = false;
        let fresh = fingerprint(&path);
        let other_file = self.path.as_ref() != Some(&path);
        if other_file || fresh != self.seen {
            if other_file {
                self.loaded = None; // do not keep the image of another file
            }
            self.path = Some(path.clone());
            self.seen = fresh;
            match self.load(ctx, &path) {
                Ok(()) => {
                    self.failure = None;
                    reloaded = true;
                }
                Err(e) => self.failure = Some(e),
            }
        }
        let Some(c) = &self.loaded else {
            // Never read: the error is carried by the node, transparent output.
            return Err(self.failure.clone().unwrap_or_else(|| projekt_i18n::t!("engine.image.unreadable")));
        };
        let fit = Fit::from_int(ctx.params.int("fit"));
        let scale = fit.scale((c.width, c.height), (output.width, output.height));
        let key = [scale[0].to_bits(), scale[1].to_bits()];
        let current = Draw { output: output.texture.clone(), scale: key };
        if !reloaded && self.drawn.as_ref().is_some_and(|d| d.output == current.output && d.scale == key) {
            return match &self.failure {
                Some(e) => Err(e.clone()),
                None => Ok(OpResult::Unchanged),
            };
        }
        let pipeline = ctx.pipeline("texture.image", &["image"], || format!("{}{}{}", header(&["image"]), WGSL_FIT, FRAGMENT))?;
        let u = Uniforms::p([scale[0], scale[1], 0.0, 0.0]);
        ctx.draw(&pipeline, &output.view, &u, &[&c.view]);
        self.drawn = Some(current);
        match &self.failure {
            // The reload failed: the previous image is shown, with the error.
            Some(e) => Err(e.clone()),
            None => Ok(OpResult::Image),
        }
    }

    fn info(&self) -> Option<String> {
        let c = self.loaded.as_ref()?;
        Some(if c.hdr { format!("{}x{} HDR", c.width, c.height) } else { format!("{}x{}", c.width, c.height) })
    }
}

operator!("texture.image", Image);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-image-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Pattern without regularity: each pixel has its own colour.
    fn pattern(l: u32, h: u32) -> image::RgbaImage {
        image::RgbaImage::from_fn(l, h, |x, y| {
            image::Rgba([(x * 255 / (l - 1)) as u8, (y * 255 / (h - 1)) as u8, ((x * 7 + y * 13) % 256) as u8, 255])
        })
    }

    #[test]
    fn png_read_pixel_exact() {
        let Some(mut e) = engine() else { return };
        let d = folder("png");
        let expected = pattern(64, 36);
        expected.save(d.join("motif.png")).unwrap();
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.image");
        param(&mut g, n, "file", ParamValue::Text(d.join("motif.png").to_string_lossy().into_owned()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let read = e.read_rgba8(n).unwrap();
        assert_eq!(read.dimensions(), (64, 36));
        for (x, y, p) in read.enumerate_pixels() {
            assert_eq!(p, expected.get_pixel(x, y), "pixel ({x}, {y})");
        }
        assert_eq!(e.info(n), Some("64x36"));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn path_relative_to_project_and_formats() {
        let Some(mut e) = engine() else { return };
        let d = folder("relatif");
        std::fs::create_dir_all(d.join("media")).unwrap();
        let expected = pattern(64, 36);
        expected.save(d.join("media/a.webp")).unwrap();
        image::DynamicImage::ImageRgba8(expected.clone()).to_rgb8().save(d.join("media/a.jpg")).unwrap();
        e.set_project_folder(Some(&d));
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.image");
        param(&mut g, n, "file", ParamValue::Text("media/a.webp".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let read = e.read_rgba8(n).unwrap();
        assert!(read.enumerate_pixels().all(|(x, y, p)| p == expected.get_pixel(x, y)), "lossless WebP");
        // JPEG: lossy, within a few levels on average.
        param(&mut g, n, "file", ParamValue::Text("media/a.jpg".into()));
        e.evaluate(g.graph(), 0.1, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let read = e.read_rgba8(n).unwrap();
        let diff: u32 = read
            .enumerate_pixels()
            .map(|(x, y, p)| (0..3).map(|i| (p.0[i] as i32 - expected.get_pixel(x, y).0[i] as i32).unsigned_abs()).sum::<u32>())
            .sum();
        assert!(diff / (64 * 36 * 3) < 12, "mean JPEG difference {}", diff / (64 * 36 * 3));
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn hot_reload() {
        let Some(mut e) = engine() else { return };
        let d = folder("chaud");
        let f = d.join("c.png");
        image::RgbaImage::from_pixel(64, 36, image::Rgba([255, 0, 0, 255])).save(&f).unwrap();
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.image");
        param(&mut g, n, "file", ParamValue::Text(f.to_string_lossy().into_owned()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(5, 5).0, [255, 0, 0, 255]);
        // Same file, other content (different file size): reloaded at the next check.
        image::RgbaImage::from_fn(64, 36, |x, _| image::Rgba([0, (x * 4) as u8, 255, 255])).save(&f).unwrap();
        crate::files::expire_stamp(&f);
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(10, 5).0, [0, 40, 255, 255]);
        // Invalid file: error carried, last image kept.
        std::fs::write(&f, b"pas une image").unwrap();
        crate::files::expire_stamp(&f);
        e.evaluate(g.graph(), 2.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(10, 5).0, [0, 40, 255, 255]);
        let _ = std::fs::remove_dir_all(d);
    }

    /// RGBA values of the Rgba16Float output of `node`, row by row.
    fn read_rgba16f(e: &crate::Engine, node: projekt_graph::NodeId) -> (u32, u32, Vec<[f32; 4]>) {
        let t = e.port_texture(node, "output").expect("output texture");
        assert_eq!(t.format, projekt_graph::TextureFormat::Rgba16Float);
        let (w, h) = (t.width, t.height);
        let row = (w * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = e.device().create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = e.device().create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        e.queue().submit(Some(enc.finish()));
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = buffer.slice(..).get_mapped_range().unwrap();
        let texel = |x: u32, y: u32| -> [f32; 4] {
            let o = (y * row + x * 8) as usize;
            std::array::from_fn(|c| crate::f16_to_f32(u16::from_le_bytes([data[o + 2 * c], data[o + 2 * c + 1]])))
        };
        let values = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| texel(x, y)).collect();
        (w, h, values)
    }

    /// Radiance HDR and OpenEXR images keep their values above 1 (Rgba16Float output).
    #[test]
    fn hdr_and_exr_images_keep_their_high_values() {
        let Some(mut e) = engine() else { return };
        let d = folder("hdr");
        let left = [4.0, 0.25, 0.0];
        let right = [0.0, 0.5, 2.5];
        let img = image::Rgb32FImage::from_fn(8, 4, |x, _| image::Rgb(if x < 4 { left } else { right }));
        img.save(d.join("sky.hdr")).unwrap();
        image::DynamicImage::ImageRgb32F(img).to_rgba32f().save(d.join("sky.exr")).unwrap();
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.image");
        // Stretched: the left half of the output is the left half of the image.
        param(&mut g, n, "fit", ParamValue::Int(2));
        for (k, name) in ["sky.hdr", "sky.exr"].into_iter().enumerate() {
            param(&mut g, n, "file", ParamValue::Text(d.join(name).to_string_lossy().into_owned()));
            e.evaluate(g.graph(), k as f32, &[n]).unwrap();
            assert_eq!(e.error(n), None, "{name}");
            assert_eq!(e.info(n), Some("8x4 HDR"), "{name}");
            let (w, h, values) = read_rgba16f(&e, n);
            for (x, expected) in [(w / 8, left), (w - w / 8, right)] {
                let got = values[((h / 2) * w + x) as usize];
                for c in 0..3 {
                    assert!((got[c] - expected[c]).abs() < 0.02, "{name} at x = {x}: {got:?}, expected {expected:?}");
                }
            }
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// DWAB-compressed OpenEXR (the HDRIs shipped with Blender) is decoded, lossy but close.
    #[test]
    fn dwab_exr_images_are_read() {
        use exr::prelude::*;
        let Some(mut e) = engine() else { return };
        let d = folder("dwab");
        let left = [4.0, 0.25, 0.0];
        let right = [0.0, 0.5, 2.5];
        // 64x32 so that the 32-pixel-high DWA blocks are full.
        let pixel = |p: Vec2<usize>| {
            let [r, g, b] = if p.x() < 32 { left } else { right };
            (f16::from_f32(r), f16::from_f32(g), f16::from_f32(b))
        };
        let encoding = Encoding { compression: Compression::DWAB(None), ..Encoding::default() };
        let layer = Layer::new((64, 32), LayerAttributes::default(), encoding, SpecificChannels::rgb(pixel));
        Image::from_layer(layer).write().to_file(d.join("sky.exr")).unwrap();
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.image");
        param(&mut g, n, "fit", ParamValue::Int(2));
        param(&mut g, n, "file", ParamValue::Text(d.join("sky.exr").to_string_lossy().into_owned()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert_eq!(e.info(n), Some("64x32 HDR"));
        let (w, h, values) = read_rgba16f(&e, n);
        for (x, expected) in [(w / 8, left), (w - w / 8, right)] {
            let got = values[((h / 2) * w + x) as usize];
            for c in 0..3 {
                assert!((got[c] - expected[c]).abs() < 0.05 * expected[c].max(1.0), "x = {x}: {got:?}, expected {expected:?}");
            }
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn image_fits() {
        let Some(mut e) = engine() else { return };
        let d = folder("ajust");
        // Red 2:1 image in the 64x36 (16:9) output.
        image::RgbaImage::from_pixel(64, 32, image::Rgba([255, 0, 0, 255])).save(d.join("r.png")).unwrap();
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.image");
        param(&mut g, n, "file", ParamValue::Text(d.join("r.png").to_string_lossy().into_owned()));
        // Show everything: transparent bars at the top and bottom.
        param(&mut g, n, "fit", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let i = e.read_rgba8(n).unwrap();
        assert_eq!(i.get_pixel(32, 0).0[3], 0);
        assert_eq!(i.get_pixel(32, 18).0, [255, 0, 0, 255]);
        // Fill and stretch: everything is covered.
        for choice in [0, 2] {
            param(&mut g, n, "fit", ParamValue::Int(choice));
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            let i = e.read_rgba8(n).unwrap();
            assert!(i.pixels().all(|p| p.0 == [255, 0, 0, 255]), "fit {choice}");
        }
        let _ = std::fs::remove_dir_all(d);
    }
}
