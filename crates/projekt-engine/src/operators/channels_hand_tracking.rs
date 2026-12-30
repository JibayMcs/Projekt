//! `channels.hand_tracking`: hands found in any texture (camera, video, NDI...) by the local
//! MediaPipe Hands models ([`hand_models`]), with the channels, gestures and skeleton of every
//! hand source ([`crate::hands::HandSourceNode`]).
//!
//! Each evaluation, without ever waiting:
//! 1. takes the latest result of the worker thread (hands of an earlier image) as the frame;
//! 2. collects the input image read back from the GPU (asynchronous readback of the input,
//!    downscaled on the GPU to at most [`ANALYSIS_SIDE`] pixels, see `share::readback`) and
//!    hands it to the worker if it is idle (otherwise the image is dropped);
//! 3. encodes the readback of the current input image.
//!
//! The worker runs the palm detector (letterboxed 192 x 192 image) and the landmark model on
//! rotated 224 x 224 crops of that image, and tracks the hands from one image to the next.

// The models live next to `hands.rs` but are only used by this node: included here, so that the
// crate root does not need to know about them.
#[path = "../hand_models.rs"]
pub mod hand_models;

use std::time::{Duration, Instant};

use self::hand_models::{HandWorker, Job, Picture, TrackingSettings};
use crate::hands::{HandFrame, HandSource, HandSourceNode};
use crate::share::PixelLayout;
use crate::share::readback::Readback;
use crate::{Context, operator};

/// Longer side of the image read back for the analysis, pixels: enough for the landmark crops
/// of a hand at arm's length, small enough to read back every frame.
const ANALYSIS_SIDE: u32 = 640;

const INPUT: &str = "input";
/// Flips the image the model sees (selfie view); unlike the common `hand_mirror_x`, which
/// flips the hand space of the channels.
const MIRROR: &str = "mirror";
const MAX_HANDS: &str = "max_hands";
const DETECTION_THRESHOLD: &str = "detection_threshold";
const PRESENCE_THRESHOLD: &str = "presence_threshold";

/// Size of the analysis image for an input of `width` x `height`: the same aspect ratio, the
/// longer side at most [`ANALYSIS_SIDE`].
fn analysis_size(width: u32, height: u32) -> (u32, u32) {
    let long = width.max(height).max(1);
    if long <= ANALYSIS_SIDE {
        return (width.max(1), height.max(1));
    }
    let scale = ANALYSIS_SIDE as f32 / long as f32;
    (((width as f32 * scale).round() as u32).max(1), ((height as f32 * scale).round() as u32).max(1))
}

/// The camera hand source: readback, worker and statistics.
#[derive(Default)]
pub struct CameraHands {
    worker: Option<HandWorker>,
    readback: Readback,
    /// Origin of the frame timestamps.
    origin: Option<Instant>,
    /// Results received over the last second (for the analysis rate).
    results: Vec<Instant>,
    /// Smoothed inference time, milliseconds.
    inference_ms: f32,
    hands: usize,
    /// The input is not connected.
    no_input: bool,
}

impl CameraHands {
    fn seconds(&mut self, now: Instant) -> f64 {
        now.duration_since(*self.origin.get_or_insert(now)).as_secs_f64()
    }
}

impl HandSource for CameraHands {
    fn poll(&mut self, ctx: &mut Context<'_>) -> Result<Option<HandFrame>, String> {
        let now = ctx.now();
        let Some(input) = ctx.texture(INPUT).cloned() else {
            // Nothing to look at: no hand (the channels go to their lost state).
            self.no_input = true;
            return Ok(Some(HandFrame::new(self.seconds(now))));
        };
        self.no_input = false;
        if self.worker.is_none() {
            self.worker = Some(HandWorker::spawn()?);
        }

        // 1. Latest result. An inference error is kept and returned once the steps 2 and 3 ran,
        // so that the image in hand is still submitted and read back.
        let mut frame = None;
        let mut failure = None;
        if let Some(outcome) = self.worker.as_ref().and_then(HandWorker::latest) {
            self.results.push(now);
            let ms = outcome.inference.as_secs_f32() * 1000.0;
            self.inference_ms = if self.inference_ms > 0.0 { self.inference_ms + (ms - self.inference_ms) * 0.2 } else { ms };
            match outcome.frame {
                Ok(f) => {
                    self.hands = f.hands.len();
                    frame = Some(f);
                }
                Err(e) => failure = Some(e),
            }
        }
        self.results.retain(|t| now.duration_since(*t) <= Duration::from_secs(1));

        // 2. Image read back since an earlier evaluation, to the worker if it is idle.
        if let Some(image) = self.readback.collect(ctx.device) {
            let timestamp = self.seconds(now);
            let worker = self.worker.as_ref().expect("worker started above");
            if !worker.busy() && image.layout == PixelLayout::Rgba {
                let settings = TrackingSettings {
                    max_hands: ctx.params.int(MAX_HANDS).clamp(1, 2) as usize,
                    detection_threshold: ctx.params.float(DETECTION_THRESHOLD).clamp(0.01, 0.99),
                    presence_threshold: ctx.params.float(PRESENCE_THRESHOLD).clamp(0.01, 0.99),
                };
                let picture = Picture::new(image.width as usize, image.height as usize, image.data);
                worker.submit(Job { image: picture, mirror: ctx.params.bool(MIRROR), settings, timestamp });
            }
        }

        // 3. Readback of the current image (dropped by the readback ring when it is full).
        let size = analysis_size(input.width, input.height);
        self.readback.encode(ctx, &input.view, size, PixelLayout::Rgba)?;
        match failure {
            Some(e) => Err(e),
            None => Ok(frame),
        }
    }

    fn info(&self) -> Option<String> {
        if self.no_input {
            return Some(projekt_i18n::t!("node.channels.hand_tracking.info.no_input"));
        }
        self.worker.as_ref()?;
        if self.results.is_empty() && self.inference_ms == 0.0 {
            return Some(projekt_i18n::t!("node.channels.hand_tracking.info.loading"));
        }
        Some(projekt_i18n::t!(
            "node.channels.hand_tracking.info.running",
            fps = self.results.len(),
            ms = format!("{:.1}", self.inference_ms),
            hands = self.hands
        ))
    }

    fn stop(&mut self) {
        // Demo mode: release the worker and its models, and forget the images in flight.
        *self = Self::default();
    }
}

operator!("channels.hand_tracking", HandSourceNode<CameraHands>);


#[cfg(test)]
mod tests {
    use super::*;
    use crate::hands::HandSourceNode;
    use crate::{NodeTexture, OpResult, Operator, Params};
    use projekt_graph::{NodeId, ParamValue, TextureFormat};

    #[test]
    fn hand_tracking_analysis_size_keeps_the_aspect_ratio() {
        assert_eq!(analysis_size(1920, 1080), (640, 360));
        assert_eq!(analysis_size(1080, 1920), (360, 640));
        assert_eq!(analysis_size(320, 240), (320, 240));
        assert_eq!(analysis_size(0, 0), (1, 1));
    }

    /// The node in the real engine context: with an image of a hand on its input, the worker
    /// finds it after a few evaluations, the render thread never waits for it, and the channels
    /// and skeleton are those of every hand source.
    #[test]
    fn hand_tracking_node_tracks_a_texture_without_blocking() {
        let Some(e) = crate::tests::engine() else { return };
        let (device, queue) = (e.device(), e.queue());
        let registry = projekt_graph::registry();
        let def = registry.get("channels.hand_tracking").expect("definition");
        let mut node = projekt_graph::Node {
            id: NodeId(1),
            kind: def.id.clone(),
            name: String::new(),
            position: [0.0; 2],
            params: Default::default(),
            bindings: Default::default(),
            expressions: Default::default(),
            parent: None,
            exposed: Default::default(),
            size: None,
        };
        // The photo is not a webcam's: no selfie flip.
        node.params.insert(MIRROR.to_string(), ParamValue::Bool(false));

        // The test photo as the input texture.
        let img = image::load_from_memory(include_bytes!("../../assets/models/testdata/hand_peace.jpg")).unwrap().to_rgba8();
        let (iw, ih) = img.dimensions();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test.hand_photo"),
            size: wgpu::Extent3d { width: iw, height: ih, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let photo = NodeTexture { texture, view, width: iw, height: ih, format: TextureFormat::Rgba8 };
        queue.write_texture(
            photo.texture.as_image_copy(),
            img.as_raw(),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(iw * 4), rows_per_image: Some(ih) },
            wgpu::Extent3d { width: iw, height: ih, depth_or_array_layers: 1 },
        );
        let mut inputs = std::collections::BTreeMap::new();
        inputs.insert(INPUT.to_string(), crate::operator::Input { texture: Some(photo), ..Default::default() });

        let (w, h) = (64u32, 48u32);
        let output = crate::create_texture(device, w, h, TextureFormat::Rgba8, "test.hand_tracking");
        let mut resources = crate::operator::Resources::new(device);
        let (states, pending) = (Default::default(), Default::default());
        let mut op = HandSourceNode::<CameraHands>::default();
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut slowest = Duration::ZERO;
        let mut frame = 0;
        let channels = loop {
            let mut enc = device.create_command_encoder(&Default::default());
            let start = Instant::now();
            let result = {
                let mut ctx = crate::Context {
                    device,
                    queue,
                    encoder: &mut enc,
                    node: node.id,
                    params: Params::new(&node, Some(def)),
                    time: frame as f32 / 60.0,
                    dt: 1.0 / 60.0,
                    output: Some(&output),
                    project_resolution: [w, h],
                    project_folder: None,
                    ableton: None,
                    inputs: &inputs,
                    states: &states,
                    pending: &pending,
                    resources: &mut resources,
                    preview_watched: true,
                };
                op.evaluate(&mut ctx).expect("evaluate")
            };
            slowest = slowest.max(start.elapsed());
            queue.submit(Some(enc.finish()));
            let OpResult::ChannelsAndImage(channels) = result else { panic!("{result:?}") };
            frame += 1;
            let present = channels.iter().any(|(n, v)| n == "a_presence" && *v == 1.0);
            if present || Instant::now() > deadline {
                break channels;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let value = |name: &str| channels.iter().find(|(n, _)| n == name).map(|(_, v)| *v).unwrap();
        assert_eq!(value("a_presence"), 1.0, "hand found after {frame} evaluations: {:?}", op.info());
        assert_eq!(value("hands_count"), 1.0);
        assert_eq!(channels.len(), projekt_graph::hands::channel_names().len());
        // The palm is in the upper middle of the photo (y up in hand space).
        let (x, y) = (value("a_palm_x"), value("a_palm_y"));
        assert!(x > 0.4 && x < 0.6 && y > 0.5, "palm {x}, {y}");
        // Index and middle up, ring and pinky curled.
        assert!(value("a_curl_index") < 0.2 && value("a_curl_ring") > 0.35, "curls");
        // Inference is on the worker: no evaluation waited for it (the first ones even started
        // the worker and compiled the GPU passes).
        assert!(slowest < Duration::from_millis(1000), "slowest evaluation {slowest:?}");
        assert_eq!(op.secondary_textures().len(), 1);
        let info = op.info().unwrap_or_default();
        assert!(!info.is_empty());
    }
}
