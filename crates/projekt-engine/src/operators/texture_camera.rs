//! `texture.camera`: live input of a camera or an HDMI capture card.
//!
//! - Capture runs on a dedicated thread (`projekt_video::camera::Camera`): V4L2 on Linux,
//!   Media Foundation on Windows. The render thread only takes the last frame, without waiting,
//!   and the thread reconnects by itself when the device comes back (docs/camera.md).
//! - YUYV frames are uploaded as RGBA8 (one texel = Y0 U Y1 V, half width), NV12 frames as one
//!   R8 texture (Y plane then UV plane below it); a first pass converts them to RGB at the
//!   camera's size (matrix and range of the driver, or forced). MJPEG frames arrive decoded
//!   (RGBA) and skip that pass.
//! - A second pass draws the image into the output: fit and horizontal mirror.
//! - Channels `fps` (frames received per second) and `connected` (1 while streaming) on the
//!   `channels` output.

use std::sync::Arc;

use projekt_video::YuvMatrix;
use projekt_video::camera::{Camera, CameraFrame, CameraStatus, FormatRequest, FrameLayout, default_matrix, device_list};

use crate::files::{Fit, WGSL_FIT};
use crate::{Context, NodeTexture, OpResult, Operator, Params, Uniforms, header, operator};

/// YUV to RGB at the camera's size, one output pixel per source pixel (nearest chroma).
// u.p = (layout: 0 YUYV / 1 NV12, full range, width, height) ; u.q = (Kr, Kb, 0, 0)
const CONVERT: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let p = vec2<i32>(in.pos.xy);
    var y: f32;
    var cc: vec2<f32>;
    if (u.p.x < 0.5) {
        let t = textureLoad(raw, vec2<i32>(p.x / 2, p.y), 0);
        y = select(t.z, t.x, (p.x % 2) == 0);
        cc = vec2<f32>(t.y, t.w);
    } else {
        y = textureLoad(raw, p, 0).r;
        let row = i32(u.p.w) + p.y / 2;
        let cx = (p.x / 2) * 2;
        cc = vec2<f32>(textureLoad(raw, vec2<i32>(cx, row), 0).r, textureLoad(raw, vec2<i32>(cx + 1, row), 0).r);
    }
    cc = cc - vec2<f32>(128.0 / 255.0);
    if (u.p.y < 0.5) {
        y = (y - 16.0 / 255.0) * (255.0 / 219.0);
        cc = cc * (255.0 / 224.0);
    }
    let kr = u.q.x;
    let kb = u.q.y;
    let r = y + 2.0 * (1.0 - kr) * cc.y;
    let b = y + 2.0 * (1.0 - kb) * cc.x;
    let g = (y - kr * r - kb * b) / (1.0 - kr - kb);
    return vec4<f32>(clamp(vec3<f32>(r, g, b), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

/// The RGB image into the output: fit, mirror.
// u.p = (scale x, scale y, mirror, 0)
const DISPLAY: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    var uv = in.uv;
    if (u.p.z > 0.5) {
        uv.x = 1.0 - uv.x;
    }
    let c = source_uv(uv, u.p.xy);
    if (!in_source(c)) {
        return vec4<f32>(0.0);
    }
    return textureSampleLevel(source, smp, c, 0.0);
}
"#;

/// Texture of the raw frame, as uploaded.
struct Raw {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    layout: FrameLayout,
    width: u32,
    height: u32,
}

#[derive(PartialEq)]
struct Drawn {
    output: wgpu::Texture,
    scale: [u32; 2],
    mirror: bool,
    sequence: u64,
}

#[derive(Default)]
struct CameraNode {
    camera: Option<Camera>,
    /// Device and format text of the open camera.
    opened: Option<(String, String)>,
    raw: Option<Raw>,
    /// RGB image at the camera's size (YUV formats).
    rgb: Option<NodeTexture>,
    /// Number of the frame in `raw` (0: none).
    sequence: u64,
    drawn: Option<Drawn>,
    /// Output texture of the previous evaluation: the engine considers it valid.
    last_output: Option<wgpu::Texture>,
    /// Channels last published (`fps`, `connected`).
    published: Option<[f32; 2]>,
    info: Option<String>,
    /// The last evaluation ended in an error, or the capture is stopped (for `ready`).
    waiting_device: bool,
}

/// Size of the frame to display, and its texture (RGB conversion done).
fn image_size(frame: &CameraFrame) -> (u32, u32) {
    (frame.width, frame.height)
}

impl CameraNode {
    /// Uploads a frame and converts it to RGB if it is YUV.
    fn upload(&mut self, ctx: &mut Context<'_>, f: &CameraFrame) -> Result<(), String> {
        let max = ctx.device.limits().max_texture_dimension_2d;
        let (w, h) = image_size(f);
        if w == 0 || h == 0 || w > max || h > max {
            return Err(projekt_i18n::t!("node.texture.camera.error.too_large", width = w, height = h, max = max));
        }
        let (tw, th, format, bytes_per_row) = match f.layout {
            FrameLayout::Yuyv => (w / 2, h, wgpu::TextureFormat::Rgba8Unorm, w * 2),
            FrameLayout::Nv12 => (w, h + h / 2, wgpu::TextureFormat::R8Unorm, w),
            FrameLayout::Rgba => (w, h, wgpu::TextureFormat::Rgba8Unorm, w * 4),
        };
        if (f.data.len() as u64) < u64::from(bytes_per_row) * u64::from(th) {
            return Err(projekt_i18n::t!("node.texture.camera.error.incomplete"));
        }
        if !self.raw.as_ref().is_some_and(|r| (r.layout, r.width, r.height) == (f.layout, w, h)) {
            let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.camera.raw"),
                size: wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.raw = Some(Raw { texture, view, layout: f.layout, width: w, height: h });
        }
        let raw = self.raw.as_ref().unwrap();
        ctx.queue.write_texture(
            raw.texture.as_image_copy(),
            &f.data[..(bytes_per_row * th) as usize],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: Some(th) },
            wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
        );
        if f.layout == FrameLayout::Rgba {
            self.rgb = None;
            return Ok(());
        }
        let output_format = ctx.output_texture()?.format;
        if !self.rgb.as_ref().is_some_and(|t| (t.width, t.height, t.format) == (w, h, output_format)) {
            self.rgb = Some(ctx.create_texture(w, h, output_format));
        }
        let matrix = match ctx.params.int("color_matrix") {
            1 => YuvMatrix::Bt601,
            2 => YuvMatrix::Bt709,
            _ => f.matrix.unwrap_or_else(|| default_matrix(h)),
        };
        let full_range = match ctx.params.int("color_range") {
            1 => false,
            2 => true,
            _ => f.full_range.unwrap_or(false),
        };
        let pipeline = ctx.pipeline("texture.camera.convert", &["raw"], || format!("{}{}", header(&["raw"]), CONVERT))?;
        let (kr, kb) = matrix.coefficients();
        let u = Uniforms {
            p: [if f.layout == FrameLayout::Nv12 { 1.0 } else { 0.0 }, f32::from(full_range), w as f32, h as f32],
            q: [kr, kb, 0.0, 0.0],
            ..Default::default()
        };
        let raw_view = self.raw.as_ref().unwrap().view.clone();
        let target = self.rgb.as_ref().unwrap().view.clone();
        ctx.draw(&pipeline, &target, &u, &[&raw_view]);
        Ok(())
    }

    /// Source of the display pass: the RGB conversion, or the decoded MJPEG frame.
    fn source(&self) -> Option<(wgpu::TextureView, u32, u32)> {
        let raw = self.raw.as_ref()?;
        match &self.rgb {
            Some(t) if raw.layout != FrameLayout::Rgba => Some((t.view.clone(), t.width, t.height)),
            _ if raw.layout == FrameLayout::Rgba => Some((raw.view.clone(), raw.width, raw.height)),
            _ => None,
        }
    }

    /// Error shown on the node for a camera that does not stream.
    fn status_error(status: &CameraStatus, device: &str) -> Option<String> {
        let name = device.trim();
        match status {
            CameraStatus::Opening | CameraStatus::Running { .. } => None,
            CameraStatus::Missing if name.is_empty() => Some(projekt_i18n::t!("node.texture.camera.error.no_device")),
            CameraStatus::Missing => Some(projekt_i18n::t!("node.texture.camera.error.unavailable", name = name)),
            CameraStatus::Failed(e) => Some(e.clone()),
            CameraStatus::Lost(e) => Some(projekt_i18n::t!("node.texture.camera.error.lost", e = e)),
        }
    }

    /// Info text of the node: device and mode, or the devices present.
    fn info_text(status: &CameraStatus, fps: f32) -> String {
        match status {
            CameraStatus::Running { device, mode } => {
                let measured = if fps > 0.0 { format!("{fps:.1}") } else { "--".into() };
                projekt_i18n::t!("node.texture.camera.info.running", device = device, mode = mode.text(), fps = measured)
            }
            CameraStatus::Opening => projekt_i18n::t!("node.texture.camera.info.opening"),
            _ => {
                let names: Vec<String> = device_list().iter().map(|d| d.name.clone()).collect();
                let list = if names.is_empty() { projekt_i18n::t!("node.texture.camera.info.none") } else { names.join(", ") };
                projekt_i18n::t!("node.texture.camera.info.devices", list = list)
            }
        }
    }

    /// Result of an evaluation: channels published when they changed, and only when the
    /// output texture is already valid for the engine (a drawn image is reported as an image
    /// the first time a texture is used, since the engine clears an image it thinks invalid).
    fn finish(&mut self, output: &wgpu::Texture, drew: bool, channels: [f32; 2]) -> OpResult {
        let known_output = self.last_output.as_ref() == Some(output);
        self.last_output = Some(output.clone());
        if drew && !known_output {
            return OpResult::Image;
        }
        if drew || self.published != Some(channels) {
            self.published = Some(channels);
            return OpResult::Channels(vec![("fps".to_string(), channels[0]), ("connected".to_string(), channels[1])]);
        }
        OpResult::Unchanged
    }
}

impl Operator for CameraNode {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.bool("active")
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let output_texture = output.texture.clone();
        if !ctx.params.bool("active") {
            self.camera = None;
            self.opened = None;
            self.waiting_device = true;
            self.info = Some(projekt_i18n::t!("node.texture.camera.info.stopped"));
            return Ok(self.finish(&output_texture, false, [0.0, 0.0]));
        }
        let device = ctx.params.text("device");
        let format = ctx.params.text("format");
        let request = FormatRequest::parse(&format)?;
        let wanted = (device.clone(), format.clone());
        if self.opened.as_ref() != Some(&wanted) {
            self.camera = Some(Camera::open(device.clone(), request, self.camera.take()));
            self.opened = Some(wanted);
            // The last image stays displayed until the new camera sends one, but it no longer
            // counts as a frame of this camera.
            self.sequence = 0;
        }
        let camera = self.camera.as_ref().unwrap();
        let status = camera.status();
        let fps = camera.fps();
        let streaming = matches!(status, CameraStatus::Running { .. });
        let frame: Option<Arc<CameraFrame>> = if streaming && camera.sequence() != self.sequence { camera.latest() } else { None };
        self.info = Some(Self::info_text(&status, fps));
        let mut new_frame = false;
        if let Some(f) = frame
            && f.sequence != self.sequence
        {
            self.sequence = f.sequence;
            self.upload(ctx, &f)?;
            new_frame = true;
        }
        let connected = streaming && self.sequence > 0;
        let channels = [if streaming { fps } else { 0.0 }, f32::from(u8::from(connected))];
        if let Some(e) = Self::status_error(&status, &device) {
            self.waiting_device = true;
            // The channels drop to zero first (an error keeps the previous ones), then the error.
            if self.published != Some(channels) {
                return Ok(self.finish(&output_texture, false, channels));
            }
            self.last_output = Some(output_texture);
            return Err(e);
        }
        self.waiting_device = false;
        let Some((source, w, h)) = self.source() else {
            return Ok(self.finish(&output_texture, false, channels));
        };
        let scale = Fit::from_int(ctx.params.int("fit")).scale((w, h), (output.width, output.height));
        let mirror = ctx.params.bool("mirror");
        let current = Drawn { output: output_texture.clone(), scale: [scale[0].to_bits(), scale[1].to_bits()], mirror, sequence: self.sequence };
        let drew = new_frame || self.drawn.as_ref() != Some(&current);
        if drew {
            let pipeline =
                ctx.pipeline("texture.camera.display", &["source"], || format!("{}{}{}", header(&["source"]), WGSL_FIT, DISPLAY))?;
            let u = Uniforms::p([scale[0], scale[1], f32::from(u8::from(mirror)), 0.0]);
            ctx.draw(&pipeline, &output.view, &u, &[&source]);
            self.drawn = Some(current);
        }
        Ok(self.finish(&output_texture, drew, channels))
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }

    /// Ready once a frame is displayed, or when no frame can come (no device, error, stopped).
    fn ready(&self) -> bool {
        self.drawn.is_some() || self.waiting_device
    }
}

operator!("texture.camera", CameraNode);

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};
    use projekt_video::YuvMatrix;
    use projekt_video::camera::{self, CameraFrame, FormatOption, FrameLayout, Mode, PixelFormat};

    const W: u32 = 64;
    const H: u32 = 36;

    /// Synthetic YUV values of pixel (x, y): luma ramp, chroma varying in x and y.
    fn yuv(x: u32, y: u32) -> (u8, u8, u8) {
        ((16 + x * 3 + y) as u8, (64 + x * 2) as u8, (200 - y * 3) as u8)
    }

    fn yuyv_bytes(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::new();
        for y in 0..h {
            for x in (0..w).step_by(2) {
                let (y0, u, v) = yuv(x, y);
                let (y1, _, _) = yuv(x + 1, y);
                out.extend_from_slice(&[y0, u, y1, v]);
            }
        }
        out
    }

    fn nv12_bytes(w: u32, h: u32) -> Vec<u8> {
        let mut out: Vec<u8> = (0..h).flat_map(|y| (0..w).map(move |x| yuv(x, y).0)).collect();
        for y in (0..h).step_by(2) {
            for x in (0..w).step_by(2) {
                let (_, u, v) = yuv(x, y);
                out.extend_from_slice(&[u, v]);
            }
        }
        out
    }

    fn jpeg_bytes(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 4) as u8, (y * 7) as u8, 128]));
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&img).unwrap();
        out
    }

    fn raw_bytes(format: PixelFormat, w: u32, h: u32) -> Vec<u8> {
        match format {
            PixelFormat::Yuyv => yuyv_bytes(w, h),
            PixelFormat::Nv12 => nv12_bytes(w, h),
            PixelFormat::Mjpeg => jpeg_bytes(w, h),
        }
    }

    /// Virtual device streaming the synthetic frame in `format` at 60 frames per second.
    fn virtual_camera(name: &str, format: PixelFormat) {
        camera::set_hardware_enabled(false);
        let generator: camera::FrameGenerator = Arc::new(move |m: &Mode, _| raw_bytes(m.format, m.width, m.height));
        camera::add_virtual_device(name, vec![FormatOption { format, width: W, height: H, rates: vec![60.0] }], generator);
    }

    fn camera_node(g: &mut History, device: &str) -> NodeId {
        let n = add_node(g, "texture.camera");
        param(g, n, "device", ParamValue::Text(device.into()));
        param(g, n, "tex_resolution", ParamValue::Int(2));
        param(g, n, "tex_width", ParamValue::Int(W as i32));
        param(g, n, "tex_height", ParamValue::Int(H as i32));
        param(g, n, "tex_format", ParamValue::Int(1)); // 8-bit RGBA: exact comparisons
        param(g, n, "fit", ParamValue::Int(2));
        n
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(c, _)| c == name).map_or(-1.0, |(_, v)| *v)
    }

    /// Evaluates until `done` (at most five seconds), advancing time.
    fn evaluate_until(e: &mut crate::Engine, g: &History, n: NodeId, t: &mut f32, done: impl Fn(&crate::Engine) -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            *t += 1.0 / 60.0;
            e.evaluate(g.graph(), *t, &[n]).unwrap();
            if done(e) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    fn expected(format: PixelFormat) -> Vec<u8> {
        let bytes = raw_bytes(format, W, H);
        let f: CameraFrame = camera::pack_frame(format, W, H, None, &bytes).unwrap();
        assert_eq!(f.layout, if format == PixelFormat::Mjpeg { FrameLayout::Rgba } else { f.layout });
        // 36 lines: BT.601, limited range (camera defaults).
        camera::to_rgba(&f, YuvMatrix::Bt601, false)
    }

    fn max_difference(a: &[u8], b: &[u8]) -> u8 {
        a.iter().zip(b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(255)
    }

    #[test]
    fn yuyv_nv12_and_mjpeg_frames_are_converted_to_rgb() {
        let Some(mut e) = engine() else { return };
        for format in PixelFormat::ALL {
            let name = format!("projekt-test-camera-{}", format.name());
            virtual_camera(&name, format);
            let mut g = History::new(Graph::new());
            let n = camera_node(&mut g, &name);
            let mut t = 0.0;
            assert!(evaluate_until(&mut e, &g, n, &mut t, |e| channel(e, n, "connected") == 1.0), "{name}: {:?}", e.error(n));
            assert_eq!(e.error(n), None);
            // One more frame drawn on a texture already valid.
            evaluate_until(&mut e, &g, n, &mut t, |_| true);
            let read = e.read_rgba8(n).unwrap();
            assert_eq!(read.dimensions(), (W, H));
            let want = expected(format);
            let diff = max_difference(read.as_raw(), &want);
            assert!(diff <= 2, "{name}: max difference {diff} with the CPU reference");
            let info = e.info(n).unwrap_or("").to_string();
            assert!(info.contains(&format!("{W}x{H}@60 {}", format.name())), "{info}");

            // Horizontal mirror: column x shows column W - 1 - x.
            param(&mut g, n, "mirror", ParamValue::Bool(true));
            evaluate_until(&mut e, &g, n, &mut t, |_| true);
            let mirrored = e.read_rgba8(n).unwrap();
            for (x, y) in [(0, 0), (5, 10), (W - 1, H - 1)] {
                let a = mirrored.get_pixel(x, y).0;
                let b = read.get_pixel(W - 1 - x, y).0;
                assert!(max_difference(&a, &b) <= 1, "{name}: mirror at {x},{y}: {a:?} {b:?}");
            }
            camera::remove_virtual_device(&name);
        }
    }

    #[test]
    fn missing_device_gives_a_clear_error_without_panicking() {
        let Some(mut e) = engine() else { return };
        camera::set_hardware_enabled(false);
        let mut g = History::new(Graph::new());
        let n = camera_node(&mut g, "projekt-test-camera-absent");
        let mut t = 0.0;
        assert!(evaluate_until(&mut e, &g, n, &mut t, |e| e.error(n).is_some()));
        let error = e.error(n).unwrap();
        assert!(error.contains("projekt-test-camera-absent") && error.contains("indisponible"), "{error}");
        assert_eq!(channel(&e, n, "connected"), 0.0);
        assert_eq!(channel(&e, n, "fps"), 0.0);
        // The output stays transparent, the node is ready (nothing to wait for).
        assert!(e.read_rgba8(n).unwrap().pixels().all(|p| p.0[3] == 0));
        // Invalid format text: an error on the node too.
        param(&mut g, n, "format", ParamValue::Text("1280x".into()));
        t += 1.0;
        e.evaluate(g.graph(), t, &[n]).unwrap();
        assert!(e.error(n).is_some_and(|m| m.contains("1280x")), "{:?}", e.error(n));
        // Stopped capture: no error, disconnected.
        param(&mut g, n, "active", ParamValue::Bool(false));
        t += 1.0;
        e.evaluate(g.graph(), t, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert_eq!(channel(&e, n, "connected"), 0.0);
    }

    #[test]
    fn unplugged_device_reconnects_by_itself() {
        let Some(mut e) = engine() else { return };
        let name = "projekt-test-camera-unplugged";
        virtual_camera(name, PixelFormat::Yuyv);
        let mut g = History::new(Graph::new());
        let n = camera_node(&mut g, name);
        let mut t = 0.0;
        assert!(evaluate_until(&mut e, &g, n, &mut t, |e| channel(e, n, "connected") == 1.0));
        // Frames per second measured over the first second.
        assert!(evaluate_until(&mut e, &g, n, &mut t, |e| channel(e, n, "fps") > 10.0), "fps {}", channel(&e, n, "fps"));
        camera::remove_virtual_device(name);
        assert!(evaluate_until(&mut e, &g, n, &mut t, |e| e.error(n).is_some()));
        assert_eq!(channel(&e, n, "connected"), 0.0);
        // The last image is kept while the device is away.
        assert!(e.read_rgba8(n).unwrap().pixels().all(|p| p.0[3] == 255));
        virtual_camera(name, PixelFormat::Yuyv);
        assert!(evaluate_until(&mut e, &g, n, &mut t, |e| e.error(n).is_none() && channel(e, n, "connected") == 1.0));
        camera::remove_virtual_device(name);
    }
}
