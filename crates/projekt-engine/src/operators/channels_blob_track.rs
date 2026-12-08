//! `channels.blob_track`: finds the bright areas of a texture and follows them over time.
//!
//! Each evaluation, without ever waiting on the GPU:
//! 1. takes the newest reduced image read back since an earlier evaluation, if any, finds its
//!    blobs ([`detect`]) and updates the [`Tracker`];
//! 2. reduces the current input on the GPU (area average) to `analysis_width` pixels and
//!    encodes its asynchronous readback (see `share::readback`).
//!
//! The channels therefore lag by one or two frames. A blob keeps its slot (`blobN_*` channels)
//! and its identifier as long as it is matched, by nearest distance, from one analyzed image to
//! the next. The `debug` texture shows the analyzed image, the pixels above the threshold in
//! green and a circle of the color of its identifier around each blob.

use crate::share::PixelLayout;
use crate::share::readback::Readback;
use crate::{Context, NodeTexture, OpResult, Operator, Params, Uniforms, header, operator};

const DOWNSCALE: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.p.xy = size of the reduced image. Average of the source area covered by the pixel.
    let footprint = vec2<f32>(textureDimensions(input)) / u.p.xy;
    let taps = vec2<i32>(clamp(ceil(footprint * 0.5), vec2<f32>(1.0), vec2<f32>(8.0)));
    var sum = vec4<f32>(0.0);
    for (var j = 0; j < taps.y; j++) {
        for (var i = 0; i < taps.x; i++) {
            let offset = (vec2<f32>(f32(i), f32(j)) + 0.5) / vec2<f32>(taps) - 0.5;
            sum += textureSampleLevel(input, smp, in.uv + offset / u.p.xy, 0.0);
        }
    }
    return sum / f32(taps.x * taps.y);
}
"#;

const SHOW: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    return textureSampleLevel(picture, smp, in.uv, 0.0);
}
"#;

/// A bright area: center and size, normalized (`x` by the width, `y` by the height, origin at
/// the top left; `size` is the diameter of the disc of the same area, over the width).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Blob {
    x: f32,
    y: f32,
    size: f32,
}

/// Is the pixel `rgba` at least as bright as `threshold`?
fn is_bright(rgba: &[u8], threshold: f32) -> bool {
    luma(rgba) >= threshold - 1e-4
}

/// Luminance (0..1) of an RGBA8 pixel, darkened by its transparency.
fn luma(rgba: &[u8]) -> f32 {
    let [r, g, b, a] = [rgba[0], rgba[1], rgba[2], rgba[3]].map(|c| f32::from(c) / 255.0);
    (0.2126 * r + 0.7152 * g + 0.0722 * b) * a
}

/// Blobs of an RGBA8 image (8-connected areas of bright pixels) whose size is within
/// `min_size..=max_size`, the largest first.
fn detect(width: usize, height: usize, rgba: &[u8], threshold: f32, min_size: f32, max_size: f32) -> Vec<Blob> {
    let mut todo: Vec<bool> = rgba.as_chunks::<4>().0.iter().take(width * height).map(|p| is_bright(p, threshold)).collect();
    let mut stack = Vec::new();
    let mut blobs = Vec::new();
    for start in 0..todo.len() {
        if !std::mem::take(&mut todo[start]) {
            continue;
        }
        stack.push(start);
        let (mut area, mut sum_x, mut sum_y) = (0u64, 0u64, 0u64);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % width, i / width);
            area += 1;
            sum_x += x as u64;
            sum_y += y as u64;
            for ny in y.saturating_sub(1)..(y + 2).min(height) {
                for nx in x.saturating_sub(1)..(x + 2).min(width) {
                    if std::mem::take(&mut todo[ny * width + nx]) {
                        stack.push(ny * width + nx);
                    }
                }
            }
        }
        let size = 2.0 * (area as f32 / std::f32::consts::PI).sqrt() / width as f32;
        if size >= min_size && size <= max_size {
            let center = |sum: u64, side: usize| ((sum as f64 / area as f64 + 0.5) / side as f64) as f32;
            blobs.push(Blob { x: center(sum_x, width), y: center(sum_y, height), size });
        }
    }
    blobs.sort_by(|a, b| b.size.total_cmp(&a.size).then(a.y.total_cmp(&b.y)).then(a.x.total_cmp(&b.x)));
    blobs
}

#[derive(Debug, Clone, Copy)]
struct Track {
    id: u32,
    blob: Blob,
    /// Time of the last image in which it was seen.
    seen: f64,
}

/// Blobs followed from one image to the next, each in a fixed slot.
#[derive(Default)]
struct Tracker {
    slots: Vec<Option<Track>>,
    /// Last identifier given (identifiers start at 1 and are never reused).
    last_id: u32,
}

impl Tracker {
    /// Matches the blobs of a new image (largest first) with the followed ones: the closest
    /// pairs first, no farther than `max_distance` (in image widths; `aspect` is height over
    /// width). The blobs left over take the free slots.
    fn update(&mut self, blobs: &[Blob], now: f64, max_blobs: usize, max_distance: f32, persistence: f32, aspect: f32) {
        self.slots.resize(max_blobs, None);
        let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
        for (slot, track) in self.slots.iter().enumerate() {
            let Some(track) = track else { continue };
            for (i, blob) in blobs.iter().enumerate() {
                let distance = (blob.x - track.blob.x).hypot((blob.y - track.blob.y) * aspect);
                if distance <= max_distance {
                    pairs.push((distance, slot, i));
                }
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        let mut matched = vec![false; max_blobs];
        let mut taken = vec![false; blobs.len()];
        for (_, slot, i) in pairs {
            if matched[slot] || taken[i] {
                continue;
            }
            if let Some(track) = self.slots[slot].as_mut() {
                track.blob = blobs[i];
                track.seen = now;
                matched[slot] = true;
                taken[i] = true;
            }
        }
        for (slot, matched) in self.slots.iter_mut().zip(&matched) {
            if !matched && slot.is_some_and(|t| now - t.seen > f64::from(persistence)) {
                *slot = None;
            }
        }
        for (blob, _) in blobs.iter().zip(&taken).filter(|(_, taken)| !**taken) {
            // A free slot, else the one of the blob unseen for the longest time.
            let free = self.slots.iter().position(Option::is_none).or_else(|| {
                (0..max_blobs)
                    .filter(|&s| !matched[s])
                    .filter_map(|s| self.slots[s].map(|t| (s, t.seen)))
                    .filter(|(_, seen)| *seen < now)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(s, _)| s)
            });
            let Some(slot) = free else { break };
            self.last_id += 1;
            self.slots[slot] = Some(Track { id: self.last_id, blob: *blob, seen: now });
            matched[slot] = true;
        }
    }

    fn count(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    /// `count`, then the channels of each of the `max_blobs` slots. An empty slot has `active`,
    /// `id` and `size` at 0 and is at the center.
    fn channels(&self, max_blobs: usize) -> Vec<(String, f32)> {
        let mut channels = vec![("count".to_string(), self.count() as f32)];
        for slot in 0..max_blobs {
            let track = self.slots.get(slot).copied().flatten();
            let values = track.map_or([0.0, 0.0, 0.5, 0.5, 0.0], |t| [1.0, t.id as f32, t.blob.x, t.blob.y, t.blob.size]);
            for (name, value) in ["active", "id", "x", "y", "size"].iter().zip(values) {
                channels.push((format!("blob{}_{name}", slot + 1), value));
            }
        }
        channels
    }
}

/// Color of an identifier in the debug image: hues spread by the golden ratio.
fn color_of(id: u32) -> [u8; 3] {
    let hue = (id as f32 * 0.618_034).fract() * 6.0;
    [5.0, 3.0, 1.0].map(|n: f32| {
        let k = (n + hue) % 6.0;
        ((1.0 - k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0) as u8
    })
}

/// Debug image of an analyzed frame: dimmed picture, bright pixels in green, tracked blobs circled.
fn debug_picture(width: usize, height: usize, rgba: &[u8], threshold: f32, tracker: &Tracker) -> Vec<u8> {
    let mut out: Vec<u8> = rgba
        .as_chunks::<4>().0.iter()
        .take(width * height)
        .flat_map(|p| {
            let l = (luma(p) * 255.0) as u8;
            if is_bright(p, threshold) { [l / 5, l / 2 + 40, l / 5, 255] } else { [l / 3, l / 3, l / 3, 255] }
        })
        .collect();
    for track in tracker.slots.iter().flatten() {
        let (cx, cy) = (track.blob.x * width as f32, track.blob.y * height as f32);
        let radius = track.blob.size * width as f32 * 0.5 + 2.0;
        let reach = radius + 1.0;
        let color = color_of(track.id);
        for y in (cy - reach).max(0.0) as usize..((cy + reach).ceil() as usize).min(height) {
            for x in (cx - reach).max(0.0) as usize..((cx + reach).ceil() as usize).min(width) {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let ring = (dx.hypot(dy) - radius).abs() < 0.8;
                let cross = dx.abs().min(dy.abs()) < 0.6 && dx.abs().max(dy.abs()) < 3.0;
                if ring || cross {
                    out[(y * width + x) * 4..][..3].copy_from_slice(&color);
                }
            }
        }
    }
    out
}

/// Texture holding the debug image, uploaded from the CPU.
struct Picture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    size: (u32, u32),
}

impl Picture {
    fn new(device: &wgpu::Device, size: (u32, u32)) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("projekt.blob_track.debug"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Self { texture, view, size }
    }

    fn write(&self, queue: &wgpu::Queue, rgba: &[u8]) {
        queue.write_texture(
            self.texture.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.size.0 * 4), rows_per_image: Some(self.size.1) },
            wgpu::Extent3d { width: self.size.0, height: self.size.1, depth_or_array_layers: 1 },
        );
    }
}

#[derive(Default)]
struct BlobTrack {
    readback: Readback,
    tracker: Tracker,
    /// Sum of the time steps of the node, for the persistence.
    clock: f64,
    /// Reduced input.
    work: Option<NodeTexture>,
    picture: Option<Picture>,
    debug: Option<NodeTexture>,
}

impl Operator for BlobTrack {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let (source_width, source_height) = ctx
            .texture("input")
            .map(|t| (t.width, t.height))
            .ok_or_else(|| projekt_i18n::t!("engine.operator.no_texture_output"))?;
        let threshold = ctx.params.float("threshold");
        let max_blobs = ctx.params.int("max_blobs").clamp(1, 32) as usize;
        self.clock += f64::from(ctx.dt);
        self.tracker.slots.truncate(max_blobs);

        // 1. Image read back since an earlier evaluation.
        if let Some(frame) = self.readback.collect(ctx.device) {
            let (width, height) = (frame.width as usize, frame.height as usize);
            let blobs = detect(width, height, &frame.data, threshold, ctx.params.float("min_size"), ctx.params.float("max_size"));
            self.tracker.update(
                &blobs,
                self.clock,
                max_blobs,
                ctx.params.float("max_distance"),
                ctx.params.float("persistence"),
                height as f32 / width as f32,
            );
            let size = (frame.width, frame.height);
            if self.picture.as_ref().is_none_or(|p| p.size != size) {
                self.picture = Some(Picture::new(ctx.device, size));
            }
            let picture = self.picture.as_ref().expect("created above");
            picture.write(ctx.queue, &debug_picture(width, height, &frame.data, threshold, &self.tracker));
        }

        // 2. Reduction of the current image and its readback (skipped by the ring when the GPU is late).
        let width = (ctx.params.int("analysis_width").clamp(32, 640) as u32).min(source_width).max(1);
        let height = ((f64::from(source_height) * f64::from(width) / f64::from(source_width.max(1))).round() as u32).max(1);
        if self.work.as_ref().is_none_or(|t| (t.width, t.height, t.format) != (width, height, output.format)) {
            self.work = Some(ctx.create_texture(width, height, output.format));
        }
        let work = self.work.clone().expect("created above");
        let downscale = ctx.pipeline("channels.blob_track.downscale", &["input"], || format!("{}{DOWNSCALE}", header(&["input"])))?;
        let input = ctx.view_or_empty("input");
        ctx.draw(&downscale, &work.view, &Uniforms::p([width as f32, height as f32, 0.0, 0.0]), &[&input]);
        self.readback.encode(ctx, &work.view, (width, height), PixelLayout::Rgba)?;

        match &self.picture {
            Some(picture) => {
                let show = ctx.pipeline("channels.blob_track.show", &["picture"], || format!("{}{SHOW}", header(&["picture"])))?;
                ctx.draw(&show, &output.view, &Uniforms::default(), &[&picture.view]);
            }
            None => ctx.clear(&output.view, [0.0, 0.0, 0.0, 1.0]),
        }
        self.debug = Some(output.clone());
        Ok(OpResult::ChannelsAndImage(self.tracker.channels(max_blobs)))
    }

    fn info(&self) -> Option<String> {
        let work = self.work.as_ref()?;
        Some(projekt_i18n::t!("node.channels.blob_track.info", count = self.tracker.count(), width = work.width, height = work.height))
    }

    fn secondary_textures(&self) -> Vec<(String, NodeTexture)> {
        self.debug.iter().map(|t| ("debug".to_string(), t.clone())).collect()
    }

    fn gpu_bytes(&self) -> u64 {
        let work = self.work.as_ref().map_or(0, |t| u64::from(t.width) * u64::from(t.height) * crate::bytes_per_pixel(t.format));
        work + self.picture.as_ref().map_or(0, |p| u64::from(p.size.0) * u64::from(p.size.1) * 4)
    }
}

operator!("channels.blob_track", BlobTrack);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn blob(x: f32, y: f32) -> Blob {
        Blob { x, y, size: 0.1 }
    }

    fn ids(t: &Tracker) -> Vec<u32> {
        t.slots.iter().map(|s| s.map_or(0, |t| t.id)).collect()
    }

    #[test]
    fn areas_are_found_and_filtered_by_size() {
        // 8x4 image: a 2x2 square, a diagonal pair (8-connected) and a single pixel.
        let bright_pixels = [(0, 0), (1, 0), (0, 1), (1, 1), (4, 2), (5, 3), (7, 0)];
        let mut rgba = vec![0u8; 8 * 4 * 4];
        for (x, y) in bright_pixels {
            rgba[(y * 8 + x) * 4..][..4].copy_from_slice(&[255; 4]);
        }
        let all = detect(8, 4, &rgba, 1.0, 0.0, 2.0);
        assert_eq!(all.len(), 3);
        assert_eq!((all[0].x, all[0].y), (0.125, 0.25), "the largest first: {all:?}");
        assert!((all[0].size - 2.0 * (4.0 / std::f32::consts::PI).sqrt() / 8.0).abs() < 1e-6);
        assert_eq!(detect(8, 4, &rgba, 0.5, 0.15, 2.0).len(), 2, "the single pixel is too small");
        assert_eq!(detect(8, 4, &rgba, 0.5, 0.0, 0.15).len(), 1, "only the single pixel is small enough");
    }

    #[test]
    fn identifiers_follow_the_closest_blob() {
        let mut t = Tracker::default();
        let update = |t: &mut Tracker, blobs: &[Blob], now: f64| t.update(blobs, now, 3, 0.15, 0.5, 1.0);
        update(&mut t, &[blob(0.2, 0.2), blob(0.5, 0.5), blob(0.8, 0.8)], 0.0);
        assert_eq!(ids(&t), [1, 2, 3]);
        // They move, and the detections come in another order.
        update(&mut t, &[blob(0.75, 0.8), blob(0.25, 0.25), blob(0.55, 0.45)], 0.1);
        assert_eq!(ids(&t), [1, 2, 3]);
        assert_eq!(t.slots[0].unwrap().blob, blob(0.25, 0.25));
        assert_eq!(t.slots[2].unwrap().blob, blob(0.75, 0.8));
        // One disappears: kept during the persistence, then dropped.
        update(&mut t, &[blob(0.25, 0.25), blob(0.55, 0.45)], 0.4);
        assert_eq!(ids(&t), [1, 2, 3]);
        update(&mut t, &[blob(0.25, 0.25), blob(0.55, 0.45)], 1.0);
        assert_eq!(ids(&t), [1, 2, 0]);
        // A new one takes the free slot with a new identifier; a jump is a new blob too.
        update(&mut t, &[blob(0.25, 0.25), blob(0.55, 0.45), blob(0.9, 0.1)], 1.1);
        assert_eq!(ids(&t), [1, 2, 4]);
        update(&mut t, &[blob(0.25, 0.25), blob(0.55, 0.45), blob(0.5, 0.9)], 1.2);
        assert_eq!(ids(&t), [1, 2, 5], "no free slot: the unseen one is replaced");
        assert_eq!(t.channels(3).len(), 1 + 3 * 5);
    }

    const DISCS: &str = "fn disc(uv: vec2<f32>, c: vec2<f32>, r: f32) -> bool { \
        return length((uv - c) * vec2<f32>(16.0 / 9.0, 1.0)) < r; } \
        fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { \
        let on = disc(uv, vec2<f32>(p1, p2), 0.12) || disc(uv, vec2<f32>(p3, p4), 0.09) || disc(uv, vec2<f32>(p5, p6), 0.06); \
        return vec4<f32>(vec3<f32>(f32(on)), 1.0); }";

    fn get(c: &[(String, f32)], name: &str) -> f32 {
        c.iter().find(|(k, _)| k == name).unwrap_or_else(|| panic!("no channel {name}")).1
    }

    /// Moves the discs and evaluates until the blobs are read back at their new place.
    /// Returns the identifiers of the three slots.
    fn place(e: &mut crate::Engine, g: &mut History, source: NodeId, n: NodeId, frame: &mut u32, centers: [[f32; 2]; 3]) -> [f32; 3] {
        for (i, c) in centers.iter().enumerate() {
            param(g, source, &format!("p{}", i * 2 + 1), ParamValue::Float(c[0]));
            param(g, source, &format!("p{}", i * 2 + 2), ParamValue::Float(c[1]));
        }
        for _ in 0..400 {
            *frame += 1;
            e.evaluate(g.graph(), *frame as f32 / 60.0, &[n]).unwrap();
            assert_eq!(e.error(n), None);
            let c = e.channels(n);
            let arrived = (0..3).all(|i| {
                (get(c, &format!("blob{}_x", i + 1)) - centers[i][0]).abs() < 0.01
                    && (get(c, &format!("blob{}_y", i + 1)) - centers[i][1]).abs() < 0.01
            });
            if arrived {
                assert_eq!(get(c, "count"), 3.0);
                return [1, 2, 3].map(|i| get(c, &format!("blob{i}_id")));
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!("blobs not found at {centers:?}: {:?}", e.channels(n));
    }

    #[test]
    fn three_discs_keep_their_identifiers_while_moving() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(640, 360);
        let mut g = History::new(Graph::new());
        let s = add_node(&mut g, "texture.shader");
        param(&mut g, s, "code", ParamValue::Text(DISCS.into()));
        let n = add_node(&mut g, "channels.blob_track");
        link(&mut g, s, n, "input");
        let mut frame = 0;
        // Slots are filled from the largest disc to the smallest.
        let mut centers = [[0.2, 0.3], [0.5, 0.5], [0.8, 0.7]];
        let first = place(&mut e, &mut g, s, n, &mut frame, centers);
        assert_eq!(first, [1.0, 2.0, 3.0]);
        let size = get(e.channels(n), "blob1_size");
        assert!((size - 0.24 * 9.0 / 16.0).abs() < 0.01, "size {size}");
        // The first and last discs swap their heights in small steps.
        for _ in 0..8 {
            centers[0][1] += 0.05;
            centers[1][0] += 0.02;
            centers[2][1] -= 0.05;
            assert_eq!(place(&mut e, &mut g, s, n, &mut frame, centers), first);
        }
        assert!(e.port_texture(n, "debug").is_some());
        let debug = e.read_rgba8(n).unwrap();
        assert!(debug.pixels().any(|p| p.0[1] > p.0[0].saturating_add(40)), "bright pixels are green in the debug image");
    }
}
