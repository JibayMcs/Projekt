//! `texture.screen_capture`: live image of a screen or a window (docs/dev/td/capture-ecran.md).
//!
//! - Capture runs on a dedicated thread (`projekt_video::screen::ScreenCapture`): X11 or the
//!   desktop portal and PipeWire on Linux, DXGI Desktop Duplication and GDI on Windows. The render thread only takes the last frame,
//!   without waiting; the thread looks for the source again when it goes away.
//! - Frames arrive as BGRA and are uploaded as `Bgra8Unorm` (no conversion pass); the raw
//!   texture is only recreated when the captured size changes. One pass draws it into the
//!   output (fit, opaque), so the output keeps the node's resolution whatever the source does.
//! - Region, cursor and rate change without reopening the source; only `source` reopens it.
//! - Sources of the desktop portal open a system dialog, once per activation: the operator tells
//!   the capture module when the user turns the node off or changes its source, the only moments
//!   after which a refused source may be asked again.
//! - Channels `fps` (frames captured per second) and `connected` (1 while capturing).

use std::sync::Arc;

use projekt_video::screen::{CaptureOptions, CaptureStatus, Region, ScreenCapture, ScreenFrame, allow_portal_again, platform_note, source_list, source_list_error};

use crate::files::{Fit, WGSL_FIT};
use crate::{Context, OpResult, Operator, Params, Uniforms, header, operator};

/// The captured image into the output: fit, alpha forced to 1 (X11 leaves it undefined).
// u.p = (scale x, scale y, 0, 0)
const DISPLAY: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let c = source_uv(in.uv, u.p.xy);
    if (!in_source(c)) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(textureSampleLevel(source, smp, c, 0.0).rgb, 1.0);
}
"#;

/// Texture of the last frame, as uploaded.
struct Raw {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}

#[derive(PartialEq)]
struct Drawn {
    output: wgpu::Texture,
    scale: [u32; 2],
    sequence: u64,
}

#[derive(Default)]
struct ScreenCaptureNode {
    capture: Option<ScreenCapture>,
    /// Value of `source` of the open capture.
    opened: Option<String>,
    raw: Option<Raw>,
    /// Number of the frame in `raw` (0: none).
    sequence: u64,
    drawn: Option<Drawn>,
    /// Output texture of the previous evaluation: the engine considers it valid.
    last_output: Option<wgpu::Texture>,
    /// Channels last published (`fps`, `connected`).
    published: Option<[f32; 2]>,
    info: Option<String>,
    /// No frame can come now (no source, error, stopped): for `ready`.
    waiting_source: bool,
}

/// Capture options of the parameters.
fn options(params: &Params<'_>) -> CaptureOptions {
    let int = |id: &str| params.int(id).max(0) as u32;
    CaptureOptions {
        region: Region { x: int("region_x"), y: int("region_y"), width: int("region_width"), height: int("region_height") },
        cursor: params.bool("cursor"),
        max_fps: params.float("max_fps").clamp(1.0, 240.0),
    }
}

impl ScreenCaptureNode {
    /// Uploads a frame into the raw texture (recreated only when the size changes).
    fn upload(&mut self, ctx: &mut Context<'_>, f: &ScreenFrame) -> Result<(), String> {
        let max = ctx.device.limits().max_texture_dimension_2d;
        let (w, h) = (f.width, f.height);
        if w == 0 || h == 0 || w > max || h > max {
            return Err(projekt_i18n::t!("node.texture.screen_capture.error.too_large", width = w, height = h, max = max));
        }
        if f.data.len() < (w * h * 4) as usize {
            return Ok(());
        }
        if !self.raw.as_ref().is_some_and(|r| (r.width, r.height) == (w, h)) {
            let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.screen_capture.raw"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.raw = Some(Raw { texture, view, width: w, height: h });
        }
        let raw = self.raw.as_ref().unwrap();
        ctx.queue.write_texture(
            raw.texture.as_image_copy(),
            &f.data[..(w * h * 4) as usize],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        Ok(())
    }

    /// Error shown on the node for a capture that does not run.
    fn status_error(status: &CaptureStatus, source: &str) -> Option<String> {
        let name = source.trim();
        match status {
            CaptureStatus::Opening | CaptureStatus::AwaitingUser | CaptureStatus::Running { .. } => None,
            CaptureStatus::Missing if name.is_empty() => {
                Some(source_list_error().unwrap_or_else(|| projekt_i18n::t!("node.texture.screen_capture.error.no_screen")))
            }
            CaptureStatus::Missing => Some(projekt_i18n::t!("node.texture.screen_capture.error.missing", name = name)),
            CaptureStatus::Failed(e) => Some(e.clone()),
            CaptureStatus::Lost(e) => Some(projekt_i18n::t!("node.texture.screen_capture.error.lost", e = e)),
        }
    }

    /// Info text of the node: source and size, or the sources present; the platform limit last.
    fn info_text(status: &CaptureStatus, fps: f32) -> String {
        let text = match status {
            CaptureStatus::Running { source, width, height } => {
                let measured = if fps > 0.0 { format!("{fps:.1}") } else { "--".into() };
                projekt_i18n::t!("node.texture.screen_capture.info.running", source = source, width = width, height = height, fps = measured)
            }
            CaptureStatus::Opening => projekt_i18n::t!("node.texture.screen_capture.info.opening"),
            CaptureStatus::AwaitingUser => projekt_i18n::t!("node.texture.screen_capture.info.awaiting"),
            _ => {
                let names: Vec<String> = source_list().iter().map(|s| s.value()).collect();
                let list = if names.is_empty() { projekt_i18n::t!("node.texture.screen_capture.info.none") } else { names.join(", ") };
                projekt_i18n::t!("node.texture.screen_capture.info.sources", list = list)
            }
        };
        match platform_note() {
            Some(note) => format!("{text}\n{note}"),
            None => text,
        }
    }

    /// Result of an evaluation (same rules as `texture.camera`): channels published when they
    /// change, a first drawing on an output the engine does not know yet reported as an image.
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

impl Operator for ScreenCaptureNode {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.bool("active")
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let output_texture = output.texture.clone();
        if !ctx.params.bool("active") {
            self.capture = None;
            if let Some(source) = self.opened.take() {
                allow_portal_again(&source);
            }
            self.waiting_source = true;
            self.info = Some(projekt_i18n::t!("node.texture.screen_capture.info.stopped"));
            return Ok(self.finish(&output_texture, false, [0.0, 0.0]));
        }
        let source = ctx.params.text("source");
        let wanted = options(&ctx.params);
        if self.opened.as_ref() != Some(&source) {
            if let Some(previous) = self.opened.take() {
                allow_portal_again(&previous);
            }
            // Dropping the previous capture stops its thread (within one frame).
            self.capture = Some(ScreenCapture::open(source.clone(), wanted));
            self.opened = Some(source.clone());
            // The last image stays displayed until the new source sends one.
            self.sequence = 0;
        }
        let capture = self.capture.as_ref().unwrap();
        capture.set_options(wanted);
        let status = capture.status();
        let fps = capture.fps();
        let running = matches!(status, CaptureStatus::Running { .. });
        let frame: Option<Arc<ScreenFrame>> = if running && capture.sequence() != self.sequence { capture.latest() } else { None };
        self.info = Some(Self::info_text(&status, fps));
        let mut new_frame = false;
        if let Some(f) = frame
            && f.sequence != self.sequence
        {
            self.sequence = f.sequence;
            self.upload(ctx, &f)?;
            new_frame = true;
        }
        let connected = running && self.sequence > 0;
        let channels = [if running { fps } else { 0.0 }, f32::from(u8::from(connected))];
        if let Some(e) = Self::status_error(&status, &source) {
            self.waiting_source = true;
            // The channels drop to zero first (an error keeps the previous ones), then the error.
            if self.published != Some(channels) {
                return Ok(self.finish(&output_texture, false, channels));
            }
            self.last_output = Some(output_texture);
            return Err(e);
        }
        // Nobody may ever answer the dialog: an export must not wait for it.
        self.waiting_source = status == CaptureStatus::AwaitingUser;
        let Some(raw) = self.raw.as_ref() else {
            return Ok(self.finish(&output_texture, false, channels));
        };
        let (source_view, w, h) = (raw.view.clone(), raw.width, raw.height);
        let scale = Fit::from_int(ctx.params.int("fit")).scale((w, h), (output.width, output.height));
        let current = Drawn { output: output_texture.clone(), scale: [scale[0].to_bits(), scale[1].to_bits()], sequence: self.sequence };
        let drew = new_frame || self.drawn.as_ref() != Some(&current);
        if drew {
            let pipeline =
                ctx.pipeline("texture.screen_capture.display", &["source"], || format!("{}{}{}", header(&["source"]), WGSL_FIT, DISPLAY))?;
            let u = Uniforms::p([scale[0], scale[1], 0.0, 0.0]);
            ctx.draw(&pipeline, &output.view, &u, &[&source_view]);
            self.drawn = Some(current);
        }
        Ok(self.finish(&output_texture, drew, channels))
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }

    /// Ready once a frame is displayed, or when no frame can come (no source, error, stopped).
    fn ready(&self) -> bool {
        self.drawn.is_some() || self.waiting_source
    }
}

operator!("texture.screen_capture", ScreenCaptureNode);

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};
    use projekt_video::screen::{self, SourceKind};

    const W: u32 = 48;
    const H: u32 = 32;

    /// BGRA pixel of the synthetic source at (x, y).
    fn pixel(x: u32, y: u32) -> [u8; 4] {
        [(x * 5) as u8, (y * 7) as u8, 200, 255]
    }

    fn virtual_window(name: &str) {
        screen::set_system_enabled(false);
        screen::add_virtual_source(
            SourceKind::Window,
            name,
            W,
            H,
            Arc::new(|w, h, _| (0..h).flat_map(|y| (0..w).flat_map(move |x| pixel(x, y))).collect()),
        );
    }

    fn capture_node(g: &mut History, source: &str, width: u32, height: u32) -> NodeId {
        let n = add_node(g, "texture.screen_capture");
        param(g, n, "source", ParamValue::Text(source.into()));
        param(g, n, "tex_resolution", ParamValue::Int(2));
        param(g, n, "tex_width", ParamValue::Int(width as i32));
        param(g, n, "tex_height", ParamValue::Int(height as i32));
        param(g, n, "tex_format", ParamValue::Int(1)); // 8-bit RGBA: exact comparisons
        param(g, n, "fit", ParamValue::Int(2));
        param(g, n, "max_fps", ParamValue::Float(120.0));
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

    #[test]
    fn virtual_window_is_captured_with_its_region_and_colors() {
        let Some(mut e) = engine() else { return };
        let name = "projekt-test-screen-window";
        virtual_window(name);
        let mut g = History::new(Graph::new());
        let n = capture_node(&mut g, &format!("window: {name}"), W, H);
        let mut t = 0.0;
        assert!(evaluate_until(&mut e, &g, n, &mut t, |e| channel(e, n, "connected") == 1.0), "{:?}", e.error(n));
        evaluate_until(&mut e, &g, n, &mut t, |_| true);
        assert_eq!(e.error(n), None);
        let read = e.read_rgba8(n).unwrap();
        assert_eq!(read.dimensions(), (W, H));
        for (x, y) in [(0, 0), (7, 3), (W - 1, H - 1)] {
            let [b, g_, r, _] = pixel(x, y);
            let got = read.get_pixel(x, y).0;
            assert_eq!(got, [r, g_, b, 255], "BGRA source shown as RGBA at {x},{y}");
        }
        assert!(e.info(n).unwrap_or("").contains(&format!("{W}x{H}")), "{:?}", e.info(n));

        // Region: the right half, stretched over the whole output.
        param(&mut g, n, "region_x", ParamValue::Int((W / 2) as i32));
        assert!(evaluate_until(&mut e, &g, n, &mut t, |e| e.info(n).is_some_and(|i| i.contains(&format!("{}x{H}", W / 2)))), "{:?}", e.info(n));
        evaluate_until(&mut e, &g, n, &mut t, |_| true);
        let read = e.read_rgba8(n).unwrap();
        let [b, _, r, _] = pixel(W / 2, 0);
        let got = read.get_pixel(0, 0).0;
        assert!(got[0].abs_diff(r) <= 2 && got[2].abs_diff(b) <= 3, "region origin: {got:?}");

        // Region outside the source: a readable error, no panic.
        param(&mut g, n, "region_x", ParamValue::Int(5000));
        assert!(evaluate_until(&mut e, &g, n, &mut t, |e| e.error(n).is_some()));
        assert!(e.error(n).unwrap().contains("5000"), "{:?}", e.error(n));
        screen::remove_virtual_source(name);
    }

    /// The dialog of the desktop never opens in the tests: the source is refused before it.
    #[test]
    fn hidden_system_never_asks_the_desktop() {
        let Some(mut e) = engine() else { return };
        screen::set_system_enabled(false);
        let mut g = History::new(Graph::new());
        let n = capture_node(&mut g, "portal", W, H);
        let mut t = 0.0;
        let refused = evaluate_until(&mut e, &g, n, &mut t, |e| e.error(n).is_some());
        // Elsewhere than on Linux, `portal` is an unknown source: an error as well.
        assert!(refused, "{:?}", e.info(n));
        assert_eq!(channel(&e, n, "connected"), 0.0);
    }

    #[test]
    fn missing_source_and_stopped_capture() {
        let Some(mut e) = engine() else { return };
        screen::set_system_enabled(false);
        let mut g = History::new(Graph::new());
        let n = capture_node(&mut g, "window: projekt-test-screen-absent", W, H);
        let mut t = 0.0;
        assert!(evaluate_until(&mut e, &g, n, &mut t, |e| e.error(n).is_some()));
        let error = e.error(n).unwrap();
        assert!(error.contains("projekt-test-screen-absent"), "{error}");
        assert_eq!(channel(&e, n, "connected"), 0.0);
        assert!(e.read_rgba8(n).unwrap().pixels().all(|p| p.0[3] == 0));
        // The source appears: the capture starts by itself.
        virtual_window("projekt-test-screen-absent");
        assert!(evaluate_until(&mut e, &g, n, &mut t, |e| e.error(n).is_none() && channel(e, n, "connected") == 1.0));
        // Stopped capture: no error, disconnected.
        param(&mut g, n, "active", ParamValue::Bool(false));
        t += 1.0;
        e.evaluate(g.graph(), t, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert_eq!(channel(&e, n, "connected"), 0.0);
        screen::remove_virtual_source("projekt-test-screen-absent");
    }
}
