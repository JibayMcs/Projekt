//! `texture.depth_camera`: depth image of a [`crate::depth_source`] (simulated scene or
//! recording; no real sensor is supported, see docs/dev/td/profondeur.md).
//!
//! - The source runs on its own thread; the render thread takes the last frame without waiting.
//!   An offline export reads the source directly at the project time, so that two exports give
//!   the same images.
//! - `output`: depth normalized between `near` (0) and `far` (1), as the `depth` output of
//!   Render 3D (what `texture.ssao` reads); `invert` swaps them. Pixels that are not measured
//!   are at the far value. Alpha is 0 outside the image (fit).
//! - `color`: the color image of the source, placed like the depth (transparent without one).
//! - Channels `connected`, `fps`, then the optics of `output` (`near`, `far`, `inverted`,
//!   `fov_x`, `fov_y` in degrees, `center_x`, `center_y` in image coordinates), which
//!   `geometry.depth_points` reads.

use std::sync::Arc;

use crate::depth_source::{DepthFrame, DepthSnapshot, DepthSource, DepthStatus, DepthStream, RecordingSource, Simulated};
use crate::files::{Fit, WGSL_FIT, resolve_path, stamp};
use crate::{Context, NodeTexture, OpResult, Operator, Params, Uniforms, header, operator};

/// Value of `source` for a recording (else the simulated scene).
const RECORDING: i32 = 1;
/// Longest run of missing pixels that the hole filling closes, in source pixels.
const HOLE: usize = 24;

/// Depth (16 bits in red and green, validity in alpha) into the output.
// u.p = (scale x, scale y, mirror, invert)
const DEPTH: &str = r#"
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
    let size = vec2<i32>(textureDimensions(source));
    let t = textureLoad(source, clamp(vec2<i32>(c * vec2<f32>(size)), vec2<i32>(0), size - 1), 0);
    var d = 1.0;
    if (t.a > 0.5) {
        d = (round(t.r * 255.0) * 256.0 + round(t.g * 255.0)) / 65535.0;
    }
    if (u.p.w > 0.5) {
        d = 1.0 - d;
    }
    return vec4<f32>(d, d, d, 1.0);
}
"#;

/// Color into the second output. u.p = (scale x, scale y, mirror, has color)
const COLOR: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    var uv = in.uv;
    if (u.p.z > 0.5) {
        uv.x = 1.0 - uv.x;
    }
    let c = source_uv(uv, u.p.xy);
    if (!in_source(c) || u.p.w < 0.5) {
        return vec4<f32>(0.0);
    }
    return textureSampleLevel(source, smp, c, 0.0);
}
"#;

/// Closes the runs of at most [`HOLE`] missing pixels, along the rows then the columns, with
/// the farther of the two bounding depths (the holes of a sensor are shadows on the background).
fn fill_holes(depth: &mut [f32], width: usize, height: usize) {
    let mut line = |start: usize, step: usize, len: usize| {
        let mut i = 0;
        while i < len {
            if depth[start + i * step] > 0.0 {
                i += 1;
                continue;
            }
            let from = i;
            while i < len && depth[start + i * step] <= 0.0 {
                i += 1;
            }
            if i - from > HOLE {
                continue;
            }
            let before = if from > 0 { depth[start + (from - 1) * step] } else { 0.0 };
            let after = if i < len { depth[start + i * step] } else { 0.0 };
            let value = before.max(after);
            for k in from..i {
                depth[start + k * step] = value;
            }
        }
    };
    for y in 0..height {
        line(y * width, 1, width);
    }
    for x in 0..width {
        line(x, width, height);
    }
}

/// Depth texels: normalized depth on 16 bits in red and green, alpha 0 where not measured.
fn encode_depth(frame: &DepthFrame, near: f32, far: f32, fill: bool) -> Vec<u8> {
    let mut depth = frame.depth.clone();
    for z in &mut depth {
        if !(z.is_finite() && *z > 0.0) {
            *z = 0.0;
        }
    }
    if fill {
        fill_holes(&mut depth, frame.width as usize, frame.height as usize);
    }
    depth
        .iter()
        .flat_map(|&z| {
            let d = (((z - near) / (far - near)).clamp(0.0, 1.0) * 65535.0).round() as u16;
            let [hi, lo] = d.to_be_bytes();
            [hi, lo, 0, if z > 0.0 { 255 } else { 0 }]
        })
        .collect()
}

/// Where the frames come from.
enum Feed {
    /// Live: on its own thread.
    Stream(DepthStream),
    /// Offline export: read on the render thread.
    Direct { source: Result<Box<dyn DepthSource>, String>, last: DepthSnapshot },
}

/// What opens a feed.
#[derive(Clone, PartialEq)]
struct Request {
    recording: bool,
    path: std::path::PathBuf,
    stamp: crate::files::FileStamp,
    offline: bool,
}

fn open_source(recording: bool, path: &std::path::Path) -> Result<Box<dyn DepthSource>, String> {
    if !recording {
        return Ok(Box::new(Simulated::default()));
    }
    if path.as_os_str().is_empty() {
        return Err(projekt_i18n::t!("node.texture.depth_camera.error.no_file"));
    }
    Ok(Box::new(RecordingSource::open(path)?))
}

impl Feed {
    fn open(request: &Request) -> Self {
        let (recording, path) = (request.recording, request.path.clone());
        if request.offline {
            Feed::Direct { source: open_source(recording, &path), last: DepthSnapshot::default() }
        } else {
            Feed::Stream(DepthStream::spawn(move || open_source(recording, &path)))
        }
    }

    fn snapshot(&mut self, time: f64) -> DepthSnapshot {
        match self {
            Feed::Stream(s) => s.snapshot(time),
            Feed::Direct { source, last } => {
                let next = match source {
                    Ok(s) => {
                        let rate = s.frame_rate();
                        s.next_frame(time).map(|f| (rate, f))
                    }
                    Err(e) => Err(e.clone()),
                };
                match next.and_then(|(rate, f)| f.map(|f| f.validate().map(|()| f)).transpose().map(|f| (rate, f))) {
                    Ok((rate, frame)) => {
                        last.status = DepthStatus::Running;
                        last.fps = rate;
                        if let Some(f) = frame {
                            last.frame = Some(Arc::new(f));
                            last.sequence += 1;
                        }
                    }
                    Err(e) => {
                        last.status = DepthStatus::Failed(e);
                        last.fps = 0.0;
                    }
                }
                last.clone()
            }
        }
    }
}

/// What the textures in `raw` were made from.
#[derive(PartialEq, Clone, Copy)]
struct Uploaded {
    /// Feed the frame came from: two feeds can reach the same sequence number.
    feed: u64,
    sequence: u64,
    near: u32,
    far: u32,
    fill: bool,
}

#[derive(PartialEq)]
struct Drawn {
    output: wgpu::Texture,
    uploaded: Uploaded,
    scale: [u32; 2],
    mirror: bool,
    invert: bool,
}

struct Raw {
    depth: NodeTexture,
    color: NodeTexture,
}

#[derive(Default)]
struct DepthCameraNode {
    feed: Option<(Request, Feed)>,
    raw: Option<Raw>,
    uploaded: Option<Uploaded>,
    /// Frame in `raw`, kept to upload it again when the range changes.
    frame: Option<Arc<DepthFrame>>,
    /// Number of feeds opened so far.
    feeds: u64,
    drawn: Option<Drawn>,
    color: Option<NodeTexture>,
    last_output: Option<wgpu::Texture>,
    published: Option<Vec<(String, f32)>>,
    info: Option<String>,
    /// No frame can come now (error, stopped): for `ready`.
    waiting_source: bool,
}

impl DepthCameraNode {
    fn upload(&mut self, ctx: &mut Context<'_>, frame: &DepthFrame, near: f32, far: f32, fill: bool) -> Result<(), String> {
        let (w, h) = (frame.width, frame.height);
        let max = ctx.device.limits().max_texture_dimension_2d;
        if w > max || h > max {
            return Err(projekt_i18n::t!("depth.error.size", width = w, height = h, max = max));
        }
        if !self.raw.as_ref().is_some_and(|r| (r.depth.width, r.depth.height) == (w, h)) {
            let make = |label| {
                let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                let view = texture.create_view(&Default::default());
                NodeTexture { texture, view, width: w, height: h, format: projekt_graph::TextureFormat::Rgba8 }
            };
            self.raw = Some(Raw { depth: make("projekt.depth.raw"), color: make("projekt.depth.color") });
        }
        let raw = self.raw.as_ref().expect("raw textures");
        let write = |texture: &wgpu::Texture, data: &[u8]| {
            ctx.queue.write_texture(
                texture.as_image_copy(),
                data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        };
        write(&raw.depth.texture, &encode_depth(frame, near, far, fill));
        if let Some(color) = &frame.color {
            write(&raw.color.texture, color);
        }
        Ok(())
    }

    /// Reports the drawing and the channels, only when something changed.
    fn finish(&mut self, output: &wgpu::Texture, drew: bool, channels: Vec<(String, f32)>) -> OpResult {
        self.last_output = Some(output.clone());
        if drew {
            self.published = Some(channels.clone());
            return OpResult::ChannelsAndImage(channels);
        }
        if self.published.as_ref() != Some(&channels) {
            self.published = Some(channels.clone());
            return OpResult::Channels(channels);
        }
        OpResult::Unchanged
    }
}

fn named(values: [(&str, f32); 9]) -> Vec<(String, f32)> {
    values.map(|(n, v)| (n.to_string(), v)).to_vec()
}

impl Operator for DepthCameraNode {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.bool("active")
    }

    fn external_signature(&self, params: &Params<'_>, project_folder: Option<&std::path::Path>) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        if params.int("source") != RECORDING {
            return 0;
        }
        let mut h = DefaultHasher::new();
        stamp(&resolve_path(&params.text("file"), project_folder)).hash(&mut h);
        h.finish()
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let output_texture = output.texture.clone();
        let near = ctx.params.float("near").max(0.0);
        let far = ctx.params.float("far").max(near + 0.01);
        let invert = ctx.params.bool("invert");
        let fill = ctx.params.bool("fill_holes");
        let mirror = ctx.params.bool("mirror");
        let idle = named([
            ("connected", 0.0),
            ("fps", 0.0),
            ("near", near),
            ("far", far),
            ("inverted", f32::from(u8::from(invert))),
            ("fov_x", 0.0),
            ("fov_y", 0.0),
            ("center_x", 0.5),
            ("center_y", 0.5),
        ]);
        if !ctx.params.bool("active") {
            self.feed = None;
            self.waiting_source = true;
            self.info = Some(projekt_i18n::t!("node.texture.depth_camera.info.stopped"));
            return Ok(self.finish(&output_texture, false, idle));
        }
        let recording = ctx.params.int("source") == RECORDING;
        let path = if recording && !ctx.params.text("file").trim().is_empty() {
            resolve_path(&ctx.params.text("file"), ctx.project_folder)
        } else {
            std::path::PathBuf::new()
        };
        let request = Request { recording, stamp: if recording { stamp(&path) } else { None }, path, offline: ctx.offline() };
        if self.feed.as_ref().is_none_or(|(r, _)| *r != request) {
            let feed = Feed::open(&request);
            self.feed = Some((request, feed));
            self.feeds += 1;
            // The last image stays displayed until the new source sends one. Its sequence
            // numbers restart at 1: `feeds` keeps the drawing from taking an old image for it.
            self.uploaded = None;
            self.frame = None;
        }
        let snapshot = self.feed.as_mut().expect("open feed").1.snapshot(f64::from(ctx.time));
        if let Some(f) = &snapshot.frame {
            self.frame = Some(f.clone());
        }
        let notice = if recording {
            projekt_i18n::t!("node.texture.depth_camera.info.recording")
        } else {
            projekt_i18n::t!("node.texture.depth_camera.info.simulated")
        };
        let failed = match &snapshot.status {
            DepthStatus::Failed(e) => Some(e.clone()),
            _ => None,
        };
        self.waiting_source = failed.is_some();
        let Some(frame) = self.frame.clone() else {
            self.info = Some(notice);
            if let Some(e) = failed {
                // The channels drop first (an error keeps the previous ones), then the error.
                if self.published.as_ref() != Some(&idle) {
                    return Ok(self.finish(&output_texture, false, idle));
                }
                return Err(e);
            }
            return Ok(self.finish(&output_texture, false, idle));
        };

        let size = (frame.width, frame.height);
        let scale = Fit::from_int(ctx.params.int("fit")).scale(size, (output.width, output.height));
        let k = frame.intrinsics;
        let fov = |side: u32, focal: f32, s: f32| 2.0 * (side as f32 * s * 0.5 / focal).atan().to_degrees();
        let (fov_x, fov_y) = (fov(frame.width, k.fx, scale[0]), fov(frame.height, k.fy, scale[1]));
        let mut center_x = (k.cx / frame.width as f32 - 0.5) / scale[0] + 0.5;
        if mirror {
            center_x = 1.0 - center_x;
        }
        let center_y = (k.cy / frame.height as f32 - 0.5) / scale[1] + 0.5;
        let connected = failed.is_none();
        let channels = named([
            ("connected", f32::from(u8::from(connected))),
            ("fps", if connected { snapshot.fps } else { 0.0 }),
            ("near", near),
            ("far", far),
            ("inverted", f32::from(u8::from(invert))),
            ("fov_x", fov_x),
            ("fov_y", fov_y),
            ("center_x", center_x),
            ("center_y", center_y),
        ]);
        self.info = Some(format!(
            "{notice}\n{}",
            projekt_i18n::t!(
                "node.texture.depth_camera.info.image",
                width = frame.width,
                height = frame.height,
                fov = format!("{fov_y:.1}"),
                near = format!("{near:.2}"),
                far = format!("{far:.2}")
            )
        ));
        if let Some(e) = failed {
            if self.published.as_ref() != Some(&channels) {
                return Ok(self.finish(&output_texture, false, channels));
            }
            return Err(e);
        }

        let uploaded = Uploaded { feed: self.feeds, sequence: snapshot.sequence, near: near.to_bits(), far: far.to_bits(), fill };
        if self.uploaded != Some(uploaded) {
            self.upload(ctx, &frame, near, far, fill)?;
            self.uploaded = Some(uploaded);
        }
        let current = Drawn { output: output_texture.clone(), uploaded, scale: [scale[0].to_bits(), scale[1].to_bits()], mirror, invert };
        let drew = self.drawn.as_ref() != Some(&current);
        if drew {
            if !self.color.as_ref().is_some_and(|t| (t.width, t.height, t.format) == (output.width, output.height, output.format)) {
                self.color = Some(ctx.create_texture(output.width, output.height, output.format));
            }
            let depth_pass = ctx.pipeline("texture.depth_camera.depth", &["source"], || format!("{}{}{}", header(&["source"]), WGSL_FIT, DEPTH))?;
            let color_pass = ctx.pipeline("texture.depth_camera.color", &["source"], || format!("{}{}{}", header(&["source"]), WGSL_FIT, COLOR))?;
            let raw = self.raw.as_ref().expect("uploaded");
            let (depth_view, color_view) = (raw.depth.view.clone(), raw.color.view.clone());
            let m = f32::from(u8::from(mirror));
            ctx.draw(&depth_pass, &output.view, &Uniforms::p([scale[0], scale[1], m, f32::from(u8::from(invert))]), &[&depth_view]);
            let color_target = self.color.as_ref().expect("color output").view.clone();
            ctx.draw(&color_pass, &color_target, &Uniforms::p([scale[0], scale[1], m, f32::from(u8::from(frame.color.is_some()))]), &[&color_view]);
            self.drawn = Some(current);
        }
        Ok(self.finish(&output_texture, drew, channels))
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }

    fn secondary_textures(&self) -> Vec<(String, NodeTexture)> {
        self.color.iter().map(|t| ("color".to_string(), t.clone())).collect()
    }

    fn ready(&self) -> bool {
        self.drawn.is_some() || self.waiting_source
    }
}

operator!("texture.depth_camera", DepthCameraNode);

#[cfg(test)]
mod tests {
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    use super::fill_holes;
    use crate::depth_source::{DepthFrame, Intrinsics, write_recording};
    use crate::tests::*;

    #[test]
    fn holes_take_the_farther_side_and_long_ones_stay() {
        let mut d = vec![1.0, 0.0, 0.0, 3.0];
        fill_holes(&mut d, 4, 1);
        assert_eq!(d, [1.0, 3.0, 3.0, 3.0]);
        let mut d = vec![0.0; 40];
        d[0] = 2.0;
        fill_holes(&mut d, 40, 1);
        assert_eq!(d[5], 0.0);
    }

    /// Equal within one level: half a range rounds either way.
    fn close(a: &[u8], b: &[u8]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| approx_eq(*a, *b))
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(c, _)| c == name).map_or(-1.0, |(_, v)| *v)
    }

    fn node(g: &mut History) -> NodeId {
        let n = add_node(g, "texture.depth_camera");
        param(g, n, "tex_width", ParamValue::Int(4));
        param(g, n, "tex_height", ParamValue::Int(2));
        param(g, n, "tex_format", ParamValue::Int(1));
        param(g, n, "near", ParamValue::Float(1.0));
        param(g, n, "far", ParamValue::Float(3.0));
        n
    }

    /// Offline (deterministic, no thread): normalized depth, inversion, mirror and holes of a
    /// recording, then a missing file.
    #[test]
    fn a_recording_is_normalized_between_near_and_far() {
        let Some(mut e) = engine() else { return };
        e.set_offline(true);
        let path = std::env::temp_dir().join(format!("projekt-depth-node-{}.pjdepth", std::process::id()));
        let frame = DepthFrame {
            width: 4,
            height: 2,
            depth: vec![1.0, 2.0, 3.0, 0.0, 0.5, 2.0, 9.0, 2.0],
            color: None,
            intrinsics: Intrinsics { fx: 2.0, fy: 2.0, cx: 2.0, cy: 1.0 },
            timestamp: 0.0,
        };
        write_recording(&path, &[frame]).unwrap();
        let mut g = History::new(Graph::new());
        let n = node(&mut g);
        param(&mut g, n, "source", ParamValue::Int(1));
        param(&mut g, n, "file", ParamValue::Text(path.to_string_lossy().into_owned()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let red = |e: &crate::Engine| e.read_rgba8(n).unwrap().pixels().map(|p| p.0[0]).collect::<Vec<_>>();
        assert!(close(&red(&e), &[0, 128, 255, 255, 0, 128, 255, 128]), "{:?}", red(&e));
        assert_eq!(channel(&e, n, "connected"), 1.0);
        assert!((channel(&e, n, "fov_x") - 90.0).abs() < 0.01);
        param(&mut g, n, "invert", ParamValue::Bool(true));
        param(&mut g, n, "mirror", ParamValue::Bool(true));
        e.evaluate(g.graph(), 0.1, &[n]).unwrap();
        assert!(close(&red(&e), &[0, 0, 127, 255, 127, 0, 127, 255]), "{:?}", red(&e));

        param(&mut g, n, "file", ParamValue::Text("/nonexistent.pjdepth".into()));
        for i in 0..3 {
            e.evaluate(g.graph(), 0.2 + i as f32 * 0.1, &[n]).unwrap();
        }
        assert!(e.error(n).is_some());
        assert_eq!(channel(&e, n, "connected"), 0.0);
        std::fs::remove_file(path).unwrap();
    }

    /// The depth drives Relief 3D and SSAO (same near, far and field of view as the camera).
    #[test]
    fn the_depth_suits_relief_and_ssao() {
        let Some(mut e) = engine() else { return };
        e.set_offline(true);
        let mut g = History::new(Graph::new());
        let camera = add_node(&mut g, "texture.depth_camera");
        let relief = add_node(&mut g, "texture.relief3d");
        let ssao = add_node(&mut g, "texture.ssao");
        link(&mut g, camera, relief, "depth");
        link(&mut g, camera, ssao, "depth");
        param(&mut g, ssao, "near", ParamValue::Float(0.5));
        param(&mut g, ssao, "far", ParamValue::Float(4.0));
        param(&mut g, ssao, "fov", ParamValue::Float(46.8));
        param(&mut g, ssao, "show_occlusion", ParamValue::Bool(true));
        e.evaluate(g.graph(), 0.0, &[relief, ssao]).unwrap();
        for n in [relief, ssao] {
            assert_eq!(e.error(n), None);
            let image = e.read_rgba8(n).unwrap();
            let tints: std::collections::HashSet<[u8; 4]> = image.pixels().map(|p| p.0).collect();
            assert!(tints.len() > 8, "only {} tints", tints.len());
        }
    }

    /// The simulated source gives the same images offline, at the same instants.
    #[test]
    fn the_simulated_source_is_deterministic_offline() {
        let images = || {
            let mut e = engine()?;
            e.set_offline(true);
            let mut g = History::new(Graph::new());
            let n = add_node(&mut g, "texture.depth_camera");
            e.evaluate(g.graph(), 1.5, &[n]).unwrap();
            assert_eq!(e.error(n), None);
            Some(e.read_rgba8(n).unwrap())
        };
        let Some(first) = images() else { return };
        assert_eq!(first.dimensions(), (320, 240));
        assert_eq!(Some(first), images());
    }

    /// Same instant, same size and same sequence number (the first frame of each source): when
    /// the source switches from the simulated scene to a recording, the recording is shown, not
    /// the image drawn before. A second node on the recording gives the reference image.
    #[test]
    fn switching_source_at_the_same_instant_redraws_the_image() {
        let Some(mut e) = engine() else { return };
        e.set_offline(true);
        let path = std::env::temp_dir().join(format!("projekt-depth-switch-{}.pjdepth", std::process::id()));
        // The simulated scene is 320 x 240: the recording has the same size, so the fit is the same.
        let frame = DepthFrame {
            width: 320,
            height: 240,
            depth: (0..320 * 240).map(|i| 1.0 + (i % 7) as f32 * 0.3).collect(),
            color: None,
            intrinsics: Intrinsics { fx: 300.0, fy: 300.0, cx: 160.0, cy: 120.0 },
            timestamp: 0.0,
        };
        write_recording(&path, &[frame]).unwrap();
        let red = |e: &crate::Engine, n| e.read_rgba8(n).unwrap().pixels().map(|p| p.0[0]).collect::<Vec<_>>();
        let mut g = History::new(Graph::new());
        let n = node(&mut g);
        param(&mut g, n, "source", ParamValue::Int(0));
        e.evaluate(g.graph(), 1.5, &[n]).unwrap();
        let simulated = red(&e, n);
        param(&mut g, n, "source", ParamValue::Int(1));
        param(&mut g, n, "file", ParamValue::Text(path.to_string_lossy().into_owned()));
        e.evaluate(g.graph(), 1.5, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let switched = red(&e, n);
        let reference = node(&mut g);
        param(&mut g, reference, "source", ParamValue::Int(1));
        param(&mut g, reference, "file", ParamValue::Text(path.to_string_lossy().into_owned()));
        e.evaluate(g.graph(), 1.5, &[reference]).unwrap();
        let recorded = red(&e, reference);
        std::fs::remove_file(path).unwrap();
        assert_ne!(simulated, recorded, "the two sources must differ for the test to mean anything");
        assert!(switched == recorded, "the image drawn before the switch is still shown");
    }
}
