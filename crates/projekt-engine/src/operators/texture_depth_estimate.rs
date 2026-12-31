//! `texture.depth_estimate`: depth estimated by a neural network ([`crate::depth_model`]) from any
//! texture. The nodes of an engine share one model.
//!
//! **Live, the render never waits for the model.** Each evaluation:
//! 1. takes the depth of an earlier picture if the model has finished it;
//! 2. collects the picture read back from the GPU (asynchronous readback, see `share::readback`)
//!    and hands it to the model if it is free, otherwise drops it;
//! 3. encodes the readback of the current input, when the model is free and the highest rate
//!    allows it.
//!
//! **Offline, the depth is the one of the frame shown**: what the frame has drawn so far is
//! submitted, the input is read back and the model is waited for. A picture identical to the
//! previous one is not computed again, and the smoothing follows the project time, so that two
//! exports give the same frames.
//!
//! The normalized depth (0 nearest, 1 farthest) is uploaded at the size of the model; `near`, `far`
//! and `invert` are applied while it is drawn, so they need no new computation.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use projekt_i18n::t;

use crate::depth_model::{Accelerator, DepthRange, LoadError, Picture, SHORT_SIDES, SharedModel, input_size};
use crate::share::pixels::Frame;
use crate::share::PixelLayout;
use crate::share::readback::Readback;
use crate::splat_render::f32_to_f16;
use crate::{Context, OpResult, Operator, Params, Uniforms, header, operator};

const INPUT: &str = "input";
/// Longest wait for the model in an offline rendering (opening it takes seconds, and several
/// times longer on a busy machine).
const OFFLINE_TIMEOUT: Duration = Duration::from_secs(120);
/// A readback that never came back is given up after this.
const LOST_CAPTURE: Duration = Duration::from_secs(1);
/// A picture whose result never came (dropped by the shared model because this node was not
/// evaluated for a long time) is given up after this.
const LOST_PICTURE: Duration = Duration::from_secs(10);
/// Margin on the interval of the highest rate, for the jitter of the render frames.
const JITTER: Duration = Duration::from_millis(4);

/// Depth map at (p.x, p.y) = (near, far), p.z: inverted, p.w: there is a map.
const SHOW: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    if (u.p.w < 0.5) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let d = textureSampleLevel(source, smp, in.uv, 0.0).r;
    var v = clamp((d - u.p.x) / max(u.p.y - u.p.x, 0.0001), 0.0, 1.0);
    if (u.p.z > 0.5) {
        v = 1.0 - v;
    }
    return vec4<f32>(v, v, v, 1.0);
}
"#;

/// A normalized depth map and what the next one is smoothed with.
#[derive(Clone)]
struct Map {
    at: Instant,
    size: (u32, u32),
    /// Smoothed range of the raw values.
    range: DepthRange,
    /// 0 nearest, 1 farthest.
    values: Vec<f32>,
}

/// Weight of the past after `dt` seconds, for a time constant of `tau` seconds.
fn keep(dt: f32, tau: f32) -> f32 {
    if tau > 0.0 && dt > 0.0 { (-dt / tau).exp() } else { 0.0 }
}

/// Next map from the raw values of the model (large when near) and the map before it.
fn next_map(before: Option<&Map>, raw: &[f32], size: (u32, u32), at: Instant, smoothing: f32, range_smoothing: f32) -> Map {
    let dt = before.and_then(|m| at.checked_duration_since(m.at)).map_or(0.0, |d| d.as_secs_f32());
    let mut range = DepthRange::default();
    range.include(raw);
    let kept = keep(dt, range_smoothing);
    if let Some(m) = before.filter(|m| kept > 0.0 && m.range.min <= m.range.max && range.min <= range.max) {
        range.min += (m.range.min - range.min) * kept;
        range.max += (m.range.max - range.max) * kept;
    }
    let span = range.max - range.min;
    let past = before.filter(|m| m.size == size);
    let kept = keep(dt, smoothing);
    let values = raw
        .iter()
        .enumerate()
        .map(|(i, v)| {
            // Not a number: as far as possible, like a hole. A flat picture: the middle.
            let depth = if !(span > 0.0) {
                0.5
            } else if v.is_finite() {
                1.0 - ((v - range.min) / span).clamp(0.0, 1.0)
            } else {
                1.0
            };
            past.map_or(depth, |m| depth + (m.values[i] - depth) * kept)
        })
        .collect();
    Map { at, size, range, values }
}

/// A picture handed to the model and not answered yet.
struct Pending {
    id: u64,
    generation: u64,
    picture: Picture,
    captured: Instant,
}

/// Uploaded depth map.
struct Uploaded {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

#[derive(Default)]
pub struct DepthEstimate {
    /// Identifies this node as the owner of the shared model.
    token: Rc<()>,
    model: Option<Rc<RefCell<SharedModel>>>,
    readback: Readback,
    /// When the readback in flight was encoded (live).
    capture: Option<Instant>,
    last_capture: Option<Instant>,
    pending: Option<Pending>,
    /// Last picture computed and its raw values.
    computed: Option<(Picture, Vec<f32>)>,
    /// Map of the previous instant, and of the current one (offline, an instant may be evaluated
    /// again: it is computed from the previous one each time).
    before: Option<Map>,
    current: Option<Map>,
    instant: Option<u32>,
    uploaded: Option<Uploaded>,
    /// Output texture and settings of the last drawing.
    drawn: Option<(wgpu::Texture, [u32; 3])>,
    channels: [f32; 3],
    /// Instants of the depth maps of the last second.
    results: VecDeque<Instant>,
    latency_ms: f32,
    /// No depth yet, and one is coming (live).
    waiting: bool,
    info: Option<String>,
    warning: Option<String>,
}

/// Submits what the frame has drawn so far, so that the textures of the upstream nodes exist.
fn flush(ctx: &mut Context<'_>) {
    let next = ctx.device.create_command_encoder(&Default::default());
    let done = std::mem::replace(ctx.encoder, next);
    ctx.queue.submit(Some(done.finish()));
}

fn picture(frame: Frame) -> Picture {
    let rgb = frame.data.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
    Picture { width: frame.width, height: frame.height, rgb }
}

/// The name of an accelerator, as the node's menu shows it.
fn accelerator_name(accelerator: Accelerator) -> String {
    match accelerator {
        Accelerator::Gpu => t!("node.texture.depth_estimate.param.accelerator.choice.0"),
        Accelerator::Cpu => t!("node.texture.depth_estimate.param.accelerator.choice.1"),
    }
}

impl DepthEstimate {
    /// Takes the raw values of a picture into the depth map. True if the map changed.
    fn integrate(&mut self, ctx: &Context<'_>, size: (u32, u32), raw: &[f32]) -> bool {
        // Offline, an instant is a project time; live, each depth is one more.
        let instant = ctx.offline().then(|| ctx.time.to_bits());
        if instant.is_none() || instant != self.instant {
            self.before = self.current.clone();
        }
        self.instant = instant;
        let map = next_map(
            self.before.as_ref(),
            raw,
            size,
            ctx.now(),
            ctx.params.float("smoothing"),
            ctx.params.float("range_smoothing"),
        );
        let changed = self.current.as_ref().is_none_or(|m| m.size != map.size || m.values != map.values);
        self.current = Some(map);
        changed
    }

    fn upload(&mut self, ctx: &Context<'_>) {
        let Some(map) = &self.current else { return };
        let extent = wgpu::Extent3d { width: map.size.0, height: map.size.1, depth_or_array_layers: 1 };
        if self.uploaded.as_ref().is_none_or(|u| u.texture.size() != extent) {
            let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.depth_estimate"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.uploaded = Some(Uploaded { texture, view });
        }
        let halves: Vec<u16> = map.values.iter().map(|v| f32_to_f16(*v)).collect();
        ctx.queue.write_texture(
            self.uploaded.as_ref().expect("created above").texture.as_image_copy(),
            bytemuck::cast_slice(&halves),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(map.size.0 * 2), rows_per_image: Some(map.size.1) },
            extent,
        );
    }

    /// Live: never waits. True if the depth map changed.
    fn live(&mut self, ctx: &mut Context<'_>, model: &mut SharedModel) -> Result<bool, String> {
        let now = ctx.now();
        let size = model.size();
        let mut changed = false;
        let mut failure = None;

        // 1. Depth of an earlier picture.
        if self
            .pending
            .as_ref()
            .is_some_and(|p| p.generation != model.generation() || (!model.has_result(p.id) && now.duration_since(p.captured) > LOST_PICTURE))
        {
            self.pending = None;
        }
        if let Some((values, _)) = self.pending.as_ref().and_then(|p| model.take(p.id)) {
            let pending = self.pending.take().expect("checked above");
            match values {
                Ok(raw) if raw.len() == (pending.picture.width * pending.picture.height) as usize => {
                    changed |= self.integrate(ctx, (pending.picture.width, pending.picture.height), &raw);
                    self.computed = Some((pending.picture, raw));
                    self.results.push_back(now);
                    self.latency_ms = now.duration_since(pending.captured).as_secs_f32() * 1000.0;
                }
                Ok(raw) => failure = Some(t!("engine.depth.error.inference", error = raw.len())),
                Err(e) => failure = Some(e),
            }
        }

        // 2. Picture read back since an earlier evaluation.
        if let Some(frame) = self.readback.collect(ctx.device) {
            let captured = self.capture.take().unwrap_or(now);
            let picture = picture(frame);
            if (picture.width, picture.height) == size {
                match self.computed.take() {
                    // A still picture: nothing to compute, only the smoothing goes on.
                    Some((known, raw)) if known == picture => {
                        changed |= self.integrate(ctx, size, &raw);
                        self.computed = Some((known, raw));
                    }
                    other => {
                        self.computed = other;
                        if self.pending.is_none()
                            && let Some(id) = model.submit(ctx.node, picture.clone())
                        {
                            self.pending = Some(Pending { id, generation: model.generation(), picture, captured });
                        }
                    }
                }
            }
        }

        // 3. Readback of the current picture.
        let interval = Duration::from_secs_f64(1.0 / f64::from(ctx.params.int("max_rate").clamp(1, 30)));
        let due = self.last_capture.is_none_or(|t| now.duration_since(t) + JITTER >= interval);
        let idle = self.capture.is_none_or(|t| now.duration_since(t) > LOST_CAPTURE);
        if due && idle && self.pending.is_none() && model.available(ctx.node) {
            let input = ctx.texture(INPUT).expect("checked by the caller").view.clone();
            if self.readback.encode(ctx, &input, size, PixelLayout::Rgba)? {
                self.capture = Some(now);
                self.last_capture = Some(now);
            }
        }
        while self.results.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(1)) {
            self.results.pop_front();
        }
        match failure {
            Some(e) => Err(e),
            None => Ok(changed),
        }
    }

    /// Offline: the depth of the picture of this frame. True if the depth map changed.
    fn offline(&mut self, ctx: &mut Context<'_>, model: &mut SharedModel) -> Result<bool, String> {
        let timeout = || t!("node.texture.depth_estimate.error.timeout");
        if !model.wait(OFFLINE_TIMEOUT, |m| m.accelerator().is_some()) {
            return Err(model.error().map_or_else(timeout, LoadError::to_string));
        }
        let size = model.size();
        let input = ctx.texture(INPUT).expect("checked by the caller").view.clone();
        (self.pending, self.capture) = (None, None);
        flush(ctx);
        self.readback.encode(ctx, &input, size, PixelLayout::Rgba)?;
        flush(ctx);
        // The first call asks for the mapping, the second reads it once the GPU is done.
        let early = self.readback.collect(ctx.device);
        let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
        let frame = self.readback.collect(ctx.device).or(early).ok_or_else(timeout)?;
        let picture = picture(frame);
        let raw = match self.computed.take() {
            Some((known, raw)) if known == picture => raw,
            _ => {
                // Another node may have left the model busy, live rendering before an export.
                let start = Instant::now();
                let id = loop {
                    if let Some(id) = model.submit(ctx.node, picture.clone()) {
                        break id;
                    }
                    if model.error().is_some() || start.elapsed() > OFFLINE_TIMEOUT {
                        return Err(timeout());
                    }
                    std::thread::sleep(Duration::from_millis(1));
                    model.pump();
                };
                if !model.wait(OFFLINE_TIMEOUT, |m| m.has_result(id)) {
                    return Err(timeout());
                }
                let (values, _) = model.take(id).ok_or_else(timeout)?;
                let raw = values?;
                if raw.len() != (size.0 * size.1) as usize {
                    return Err(t!("engine.depth.error.inference", error = raw.len()));
                }
                raw
            }
        };
        let changed = self.integrate(ctx, size, &raw);
        self.computed = Some((picture, raw));
        Ok(changed)
    }
}

impl Operator for DepthEstimate {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        self.waiting = false;
        let Some((width, height)) = ctx.texture(INPUT).map(|t| (t.width, t.height)) else {
            return Err(t!("engine.texture.image_input_unlinked"));
        };
        let output = ctx.output_texture()?;
        let Some(provider) = ctx.depth_provider() else {
            return Err(t!("node.texture.depth_estimate.error.unavailable"));
        };
        let side = SHORT_SIDES[ctx.params.int("resolution").clamp(0, SHORT_SIDES.len() as i32 - 1) as usize];
        let accelerator = if ctx.params.int("accelerator") == 1 { Accelerator::Cpu } else { Accelerator::Gpu };
        let wanted = input_size(width, height, side);
        let shared = match &self.model {
            Some(m) => m.clone(),
            None => {
                let m = ctx.depth_model();
                self.model = Some(m.clone());
                m
            }
        };
        let mut model = shared.borrow_mut();
        model.configure(&self.token, &provider, wanted, accelerator);
        model.pump();
        let size = model.size();
        let mut warnings = Vec::new();
        if size != wanted {
            warnings.push(t!("node.texture.depth_estimate.warning.shared", width = size.0, height = size.1));
        }
        let owner = model.requested_accelerator();
        if owner != accelerator {
            warnings.push(t!(
                "node.texture.depth_estimate.warning.shared_accelerator",
                wanted = accelerator_name(accelerator),
                current = accelerator_name(owner)
            ));
        }
        self.warning = (!warnings.is_empty()).then(|| warnings.join(" "));
        if let Some(e) = model.error() {
            // Missing files, no graphics card...: the last image stays.
            self.info = None;
            return Err(e.to_string());
        }

        let offline = ctx.offline();
        let changed = if offline { self.offline(ctx, &mut model)? } else { self.live(ctx, &mut model)? };
        if changed {
            self.upload(ctx);
        }
        self.waiting = !offline && self.current.is_none();
        let ready = f32::from(u8::from(self.current.is_some()));
        // No wall clock offline: an export must not depend on the machine.
        let channels = if offline { [0.0, 0.0, ready] } else { [self.results.len() as f32, self.latency_ms, ready] };
        self.info = Some(match model.accelerator() {
            None => t!("node.texture.depth_estimate.info.loading"),
            Some(a) if offline => t!("node.texture.depth_estimate.info.offline", accelerator = a, width = size.0, height = size.1),
            Some(a) => t!(
                "node.texture.depth_estimate.info.running",
                accelerator = a,
                width = size.0,
                height = size.1,
                fps = self.results.len(),
                ms = format!("{:.0}", self.latency_ms)
            ),
        });
        drop(model);

        let near = ctx.params.float("near");
        let far = ctx.params.float("far");
        let invert = ctx.params.bool("invert");
        let settings = [near.to_bits(), far.to_bits(), u32::from(invert)];
        let redraw = changed || self.drawn.as_ref().is_none_or(|(t, s)| *t != output.texture || *s != settings);
        if redraw {
            let pipeline = ctx.pipeline("texture.depth_estimate", &["source"], || format!("{}{SHOW}", header(&["source"])))?;
            let map = self.uploaded.as_ref().map(|u| u.view.clone());
            let u = Uniforms::p([near, far, f32::from(u8::from(invert)), f32::from(u8::from(map.is_some()))]);
            let source = map.unwrap_or_else(|| ctx.view_or_empty(""));
            ctx.draw(&pipeline, &output.view, &u, &[&source]);
            self.drawn = Some((output.texture.clone(), settings));
        }
        if !redraw && channels == self.channels {
            return Ok(OpResult::Unchanged);
        }
        self.channels = channels;
        let named = ["fps", "latency", "ready"].into_iter().zip(channels).map(|(n, v)| (n.to_string(), v)).collect();
        Ok(OpResult::ChannelsAndImage(named))
    }

    fn ready(&self) -> bool {
        !self.waiting
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }

    fn warning(&self) -> Option<String> {
        self.warning.clone()
    }

    fn gpu_bytes(&self) -> u64 {
        self.uploaded.as_ref().map_or(0, |u| u64::from(u.texture.width()) * u64::from(u.texture.height()) * 2)
    }
}

operator!("texture.depth_estimate", DepthEstimate);

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use projekt_graph::{Graph, History, NodeId, ParamValue};

    use super::*;
    use crate::Engine;
    use crate::depth_model::{DepthEstimator, Loader, Provider};
    use crate::tests::*;

    /// Stand-in of the model: the red of the picture is the raw value (bright is near).
    struct Fake {
        calls: Arc<AtomicUsize>,
        delay: Duration,
    }

    impl DepthEstimator for Fake {
        fn accelerator(&self) -> String {
            "fake".into()
        }
        fn estimate(&mut self, picture: &Picture) -> Result<Vec<f32>, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(self.delay);
            Ok(picture.rgb.as_chunks::<3>().0.iter().map(|p| f32::from(p[0])).collect())
        }
    }

    #[derive(Default)]
    struct Counts {
        loads: Arc<AtomicUsize>,
        calls: Arc<AtomicUsize>,
    }

    fn fake(counts: &Counts, delay: Duration) -> Provider {
        let (loads, calls) = (counts.loads.clone(), counts.calls.clone());
        Arc::new(move |_, _| -> Loader {
            let (loads, calls) = (loads.clone(), calls.clone());
            Box::new(move || {
                loads.fetch_add(1, Ordering::SeqCst);
                Ok(Box::new(Fake { calls, delay }) as Box<dyn DepthEstimator>)
            })
        })
    }

    /// Gradient (black left, white right) into a depth node.
    fn scene() -> (History, NodeId, NodeId) {
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "texture.gradient");
        let depth = add_node(&mut g, "texture.depth_estimate");
        link(&mut g, source, depth, "input");
        (g, source, depth)
    }

    fn evaluate(e: &mut Engine, g: &History, time: f32, node: NodeId) -> image::RgbaImage {
        e.evaluate(g.graph(), time, &[node]).unwrap();
        assert!(e.error(node).is_none(), "{:?}", e.error(node));
        e.read_rgba8(node).unwrap()
    }

    fn ends(img: &image::RgbaImage) -> (u8, u8) {
        let y = img.height() / 2;
        (img.get_pixel(2, y)[0], img.get_pixel(img.width() - 3, y)[0])
    }

    #[test]
    fn the_map_is_normalized_and_smoothed_over_time() {
        let t0 = Instant::now();
        let first = next_map(None, &[10.0, 20.0, f32::NAN], (3, 1), t0, 1.0, 1.0);
        assert_eq!(first.values, [1.0, 0.0, 1.0]);
        // One second later, a time constant of one second keeps 1/e of the past.
        let second = next_map(Some(&first), &[20.0, 10.0, 10.0], (3, 1), t0 + Duration::from_secs(1), 1.0, 0.0);
        let kept = (-1.0f32).exp();
        assert!((second.values[0] - kept).abs() < 1e-5 && (second.values[1] - (1.0 - kept)).abs() < 1e-5, "{:?}", second.values);
        let ranged = next_map(Some(&first), &[20.0, 40.0, 30.0], (3, 1), t0 + Duration::from_secs(1), 0.0, 1.0);
        assert!((ranged.range.min - (20.0 - 10.0 * kept)).abs() < 1e-4, "{:?}", ranged.range);
        assert_eq!(next_map(None, &[5.0, 5.0], (2, 1), t0, 0.0, 0.0).values, [0.5, 0.5]);
    }

    #[test]
    fn offline_each_frame_has_its_depth_and_is_computed_once() {
        let (mut g, source, depth) = scene();
        let render = |g: &mut History| {
            let mut e = engine()?;
            let counts = Counts::default();
            e.set_depth_provider(fake(&counts, Duration::from_millis(20)));
            e.set_offline(true);
            // The very first evaluation has its depth: nothing is late.
            let first = evaluate(&mut e, g, 0.0, depth);
            let (left, right) = ends(&first);
            assert!(left > 240 && right < 15, "near is black: {left}, {right}");
            // The same instant again, then the same picture later: nothing new to compute.
            assert_eq!(evaluate(&mut e, g, 0.0, depth), first);
            assert_eq!(evaluate(&mut e, g, 0.5, depth), first);
            assert_eq!(counts.calls.load(Ordering::SeqCst), 1);
            assert!(e.awaiting_data().is_empty());
            // Another picture: its depth is in the same frame.
            param(g, source, "angle", ParamValue::Float(180.0));
            let turned = evaluate(&mut e, g, 1.0, depth);
            let (left, right) = ends(&turned);
            assert!(left < 15 && right > 240, "{left}, {right}");
            assert_eq!(counts.calls.load(Ordering::SeqCst), 2);
            // Inversion redraws without computing.
            param(g, depth, "invert", ParamValue::Bool(true));
            let inverted = evaluate(&mut e, g, 1.0, depth);
            assert!(ends(&inverted).0 > 240);
            assert_eq!(counts.calls.load(Ordering::SeqCst), 2);
            param(g, depth, "invert", ParamValue::Bool(false));
            param(g, source, "angle", ParamValue::Float(0.0));
            Some((first, turned))
        };
        let Some(one) = render(&mut g) else { return };
        let Some(two) = render(&mut g) else { return };
        assert_eq!(one, two, "two exports give the same frames");
    }

    #[test]
    fn live_the_render_never_waits_for_the_model() {
        let Some(mut e) = engine() else { return };
        let counts = Counts::default();
        // Far slower than any evaluation may take.
        let delay = Duration::from_secs(3);
        e.set_depth_provider(fake(&counts, delay));
        let (g, _, depth) = scene();
        let start = Instant::now();
        let mut slowest = Duration::ZERO;
        let mut frame = 0;
        while counts.calls.load(Ordering::SeqCst) == 0 {
            let before = Instant::now();
            e.evaluate(g.graph(), frame as f32 / 60.0, &[depth]).unwrap();
            // The first evaluation compiles shaders.
            if frame > 0 {
                slowest = slowest.max(before.elapsed());
            }
            frame += 1;
            assert!(start.elapsed() < Duration::from_secs(60), "{:?}", e.error(depth));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(slowest < delay / 2, "slowest evaluation {slowest:?}");
        assert_eq!(e.awaiting_data(), [depth], "no depth yet");
        while !e.awaiting_data().is_empty() {
            e.evaluate(g.graph(), frame as f32 / 60.0, &[depth]).unwrap();
            frame += 1;
            assert!(start.elapsed() < Duration::from_secs(60), "{:?}", e.error(depth));
            std::thread::sleep(Duration::from_millis(5));
        }
        let (left, right) = ends(&e.read_rgba8(depth).unwrap());
        assert!(left > 240 && right < 15, "{left}, {right}");
    }

    #[test]
    fn a_missing_model_is_said_on_the_node() {
        let Some(mut e) = engine() else { return };
        e.set_depth_provider(Arc::new(|_, _| -> Loader { Box::new(|| Err(LoadError::Missing("install the model".into()))) }));
        e.set_offline(true);
        let (g, _, depth) = scene();
        for time in [0.0, 0.1] {
            e.evaluate(g.graph(), time, &[depth]).unwrap();
            assert_eq!(e.error(depth), Some("install the model"));
            assert!(e.awaiting_data().is_empty(), "an export does not wait for it");
        }
    }

    #[test]
    fn one_model_serves_every_node() {
        let Some(mut e) = engine() else { return };
        let counts = Counts::default();
        e.set_depth_provider(fake(&counts, Duration::ZERO));
        e.set_offline(true);
        let (mut g, source, first) = scene();
        let second = add_node(&mut g, "texture.depth_estimate");
        link(&mut g, source, second, "input");
        int(&mut g, second, "resolution", 0);
        for k in 0..3 {
            e.evaluate(g.graph(), k as f32 / 30.0, &[first, second]).unwrap();
            assert!(e.error(first).is_none() && e.error(second).is_none(), "{:?} {:?}", e.error(first), e.error(second));
        }
        assert_eq!(counts.loads.load(Ordering::SeqCst), 1);
        assert_eq!([first, second].into_iter().filter(|n| e.warning(*n).is_some()).count(), 1);
    }

    #[test]
    fn a_node_asking_another_accelerator_is_warned() {
        let Some(mut e) = engine() else { return };
        let counts = Counts::default();
        e.set_depth_provider(fake(&counts, Duration::ZERO));
        e.set_offline(true);
        let (mut g, source, first) = scene();
        int(&mut g, first, "accelerator", 0);
        let second = add_node(&mut g, "texture.depth_estimate");
        link(&mut g, source, second, "input");
        // Same size as the owner: only the accelerator differs.
        int(&mut g, second, "accelerator", 1);
        e.evaluate(g.graph(), 0.0, &[first, second]).unwrap();
        assert!(e.error(first).is_none() && e.error(second).is_none(), "{:?} {:?}", e.error(first), e.error(second));
        assert_eq!(counts.loads.load(Ordering::SeqCst), 1);
        assert_eq!(e.warning(first), None);
        let expected = t!(
            "node.texture.depth_estimate.warning.shared_accelerator",
            wanted = accelerator_name(Accelerator::Cpu),
            current = accelerator_name(Accelerator::Gpu)
        );
        assert_eq!(e.warning(second).as_deref(), Some(expected.as_str()));
        // The same accelerator as the owner: no warning.
        int(&mut g, second, "accelerator", 0);
        e.evaluate(g.graph(), 1.0 / 30.0, &[first, second]).unwrap();
        assert_eq!(e.warning(second), None);
    }

    #[test]
    fn the_depth_drives_relief_and_lidar() {
        let Some(mut e) = engine() else { return };
        let counts = Counts::default();
        e.set_depth_provider(fake(&counts, Duration::ZERO));
        e.set_offline(true);
        let (mut g, _, depth) = scene();
        // Near in white: both raise or light what is near.
        param(&mut g, depth, "invert", ParamValue::Bool(true));
        for kind in ["texture.relief3d", "texture.lidar"] {
            let node = add_node(&mut g, kind);
            g.apply(projekt_graph::Command::Connect { from: (depth, "depth".into()), to: (node, "depth".into()) }).unwrap();
            let image = evaluate(&mut e, &g, 0.0, node);
            assert!(image.pixels().any(|p| p.0 != [0, 0, 0, 255]), "{kind}: empty image");
        }
    }
}
