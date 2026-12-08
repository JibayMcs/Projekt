//! `channels.trail`: history of the last `window` seconds of every input channel.
//!
//! The `output` texture has one horizontal band per channel (the first one on top) and one column
//! per instant (the oldest on the left, the newest on the right). It holds the raw value in `r`,
//! `g` and `b` with alpha 1, for shaders that draw curves and oscilloscopes; the instants not
//! recorded yet are transparent black. At a fixed resolution of `samples` x channel count, one
//! texel is one value. The `stats` output gives `<name>_min`, `<name>_max` and `<name>_mean` over
//! the recorded instants.
//!
//! One sample is taken every `window / samples` seconds of accumulated `dt` (several when a frame
//! lasts longer, holding the current value), so the speed does not depend on the frame rate. The
//! samples live in a data texture used as a ring: a new sample writes one column, and the drawing
//! pass unrolls the ring. The texture is only created again when its size (`samples` or the number
//! of channels) changes. Nothing waits for the GPU.

use super::channels_to_texture::half_bits;
use crate::{Context, OpResult, Operator, Params, Uniforms, header, operator};

/// Most channels recorded at once.
const MAX_CHANNELS: usize = 512;

const FRAGMENT: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // p = (samples, channels, next column of the ring, recorded columns)
    let w = i32(u.p.x);
    let h = i32(u.p.y);
    let x = min(i32(floor(in.uv.x * f32(w))), w - 1);
    let band = min(i32(floor(in.uv.y * f32(h))), h - 1);
    if (x < w - i32(u.p.w)) {
        return vec4<f32>(0.0);
    }
    let v = textureLoad(data, vec2<i32>((x + i32(u.p.z)) % w, band), 0).r;
    return vec4<f32>(v, v, v, 1.0);
}
"#;

/// Samples of the channels, as a ring: the CPU side of the data texture.
#[derive(Default)]
struct Ring {
    names: Vec<String>,
    /// Number of columns.
    samples: usize,
    /// `samples` values per channel.
    values: Vec<f32>,
    /// Column the next sample goes to.
    next: usize,
    /// Recorded columns, at most `samples`.
    filled: usize,
    /// Seconds accumulated towards the next sample.
    pending: f32,
}

impl Ring {
    /// Takes the samples due after `dt` seconds and returns the columns written, oldest first.
    /// Changing the channels or the number of columns starts the history again.
    fn record(&mut self, samples: usize, window: f32, dt: f32, current: &[(String, f32)]) -> Vec<usize> {
        let restart = samples != self.samples
            || current.len() != self.names.len()
            || current.iter().zip(&self.names).any(|((a, _), b)| a != b);
        let interval = (window / samples as f32).max(1e-6);
        let pushes = if restart {
            self.names = current.iter().map(|(n, _)| n.clone()).collect();
            self.samples = samples;
            self.values = vec![0.0; samples * current.len()];
            (self.next, self.filled, self.pending) = (0, 0, 0.0);
            1
        } else {
            self.pending += dt.max(0.0);
            let pushes = ((self.pending / interval) as usize).min(samples);
            self.pending = (self.pending - pushes as f32 * interval).min(interval);
            pushes
        };
        (0..pushes)
            .map(|_| {
                let column = self.next;
                for (band, (_, v)) in current.iter().enumerate() {
                    self.values[band * samples + column] = if v.is_finite() { *v } else { 0.0 };
                }
                self.next = (column + 1) % samples;
                self.filled = (self.filled + 1).min(samples);
                column
            })
            .collect()
    }

    /// Minimum, maximum and mean of every channel over the recorded columns.
    fn stats(&self) -> Vec<(String, f32)> {
        self.names
            .iter()
            .enumerate()
            .flat_map(|(band, name)| {
                // Until the ring is full, the recorded columns are the first ones.
                let recorded = &self.values[band * self.samples..][..self.filled];
                let min = recorded.iter().copied().fold(f32::INFINITY, f32::min);
                let max = recorded.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let mean = recorded.iter().map(|v| f64::from(*v)).sum::<f64>() / recorded.len() as f64;
                [(format!("{name}_min"), min), (format!("{name}_max"), max), (format!("{name}_mean"), mean as f32)]
            })
            .collect()
    }
}

#[cfg(test)]
thread_local! {
    /// Data textures created on this thread, to check that frames reuse them.
    static CREATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct Data {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}

impl Data {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        #[cfg(test)]
        CREATED.with(|c| c.set(c.get() + 1));
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("projekt.channels_trail"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        Self { texture, view, width, height }
    }

    /// Writes one column of the ring.
    fn write(&self, queue: &wgpu::Queue, ring: &Ring, column: usize) {
        let bytes: Vec<u8> = (0..self.height as usize)
            .flat_map(|band| half_bits(ring.values[band * ring.samples + column]).to_le_bytes())
            .collect();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                origin: wgpu::Origin3d { x: column as u32, y: 0, z: 0 },
                ..self.texture.as_image_copy()
            },
            &bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(2), rows_per_image: Some(self.height) },
            wgpu::Extent3d { width: 1, height: self.height, depth_or_array_layers: 1 },
        );
    }
}

#[derive(Default)]
struct Trail {
    ring: Ring,
    data: Option<Data>,
}

impl Operator for Trail {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let samples = ctx.params.int("samples").clamp(2, 2048) as usize;
        let window = ctx.params.float("window");
        let current = ctx.channels("input");
        if current.is_empty() {
            return Err(projekt_i18n::t!("engine.channels.trail.no_channels"));
        }
        if current.len() > MAX_CHANNELS {
            return Err(projekt_i18n::t!("engine.channels.trail.too_many_channels", count = current.len(), max = MAX_CHANNELS));
        }
        let columns = self.ring.record(samples, window, ctx.dt, current);
        let (width, height) = (samples as u32, current.len() as u32);
        if self.data.as_ref().is_none_or(|d| (d.width, d.height) != (width, height)) {
            // A new size has restarted the ring: nothing older to upload.
            self.data = Some(Data::new(ctx.device, width, height));
        }
        let data = self.data.as_ref().expect("created above");
        for column in columns {
            data.write(ctx.queue, &self.ring, column);
        }
        let view = data.view.clone();
        let pipeline = ctx.pipeline("channels.trail", &["data"], || format!("{}{}", header(&["data"]), FRAGMENT))?;
        let uniforms = Uniforms {
            p: [width as f32, height as f32, self.ring.next as f32, self.ring.filled as f32],
            globals: [ctx.time, output.width as f32, output.height as f32, ctx.dt],
            ..Default::default()
        };
        ctx.draw(&pipeline, &output.view, &uniforms, &[&view]);
        Ok(OpResult::ChannelsAndImage(self.ring.stats()))
    }

    fn gpu_bytes(&self) -> u64 {
        self.data.as_ref().map_or(0, |d| u64::from(d.width) * u64::from(d.height) * 2)
    }
}

operator!("channels.trail", Trail);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue, resolution};

    fn one(v: f32) -> Vec<(String, f32)> {
        vec![("a".to_string(), v)]
    }

    fn stat(stats: &[(String, f32)], name: &str) -> f32 {
        stats.iter().find(|(n, _)| n == name).unwrap().1
    }

    #[test]
    fn ring_follows_the_time_not_the_frames() {
        let mut ring = Ring::default();
        // The first evaluation records the current value.
        assert_eq!(ring.record(4, 4.0, 0.0, &one(1.0)), [0]);
        assert!(ring.record(4, 4.0, 0.5, &one(2.0)).is_empty());
        assert_eq!(ring.record(4, 4.0, 0.5, &one(3.0)), [1]);
        // A long frame takes several samples; the ring then wraps around.
        assert_eq!(ring.record(4, 4.0, 3.0, &one(5.0)), [2, 3, 0]);
        assert_eq!(ring.values, [5.0, 3.0, 5.0, 5.0]);
        assert_eq!((ring.next, ring.filled), (1, 4));
    }

    #[test]
    fn stats_cover_the_window_only() {
        let mut ring = Ring::default();
        ring.record(3, 3.0, 0.0, &one(-2.0));
        let s = ring.stats();
        assert_eq!((stat(&s, "a_min"), stat(&s, "a_max"), stat(&s, "a_mean")), (-2.0, -2.0, -2.0));
        ring.record(3, 3.0, 1.0, &one(4.0));
        ring.record(3, 3.0, 1.0, &one(7.0));
        let s = ring.stats();
        assert_eq!((stat(&s, "a_min"), stat(&s, "a_max"), stat(&s, "a_mean")), (-2.0, 7.0, 3.0));
        // The first value leaves the window.
        ring.record(3, 3.0, 1.0, &one(1.0));
        let s = ring.stats();
        assert_eq!((stat(&s, "a_min"), stat(&s, "a_max"), stat(&s, "a_mean")), (1.0, 7.0, 4.0));
        // Another channel list starts again.
        ring.record(3, 3.0, 1.0, &[("b".to_string(), 9.0)]);
        assert_eq!(ring.filled, 1);
        assert_eq!(stat(&ring.stats(), "b_mean"), 9.0);
    }

    /// Constant node feeding a trail of 4 columns over 4 s, drawn at 4x2.
    fn setup(g: &mut History) -> (NodeId, NodeId) {
        let c = add_node(g, "channels.constant");
        param(g, c, "channels", ParamValue::Text("a = 0.25; b = 1".into()));
        let t = add_node(g, "channels.trail");
        int(g, t, "samples", 4);
        param(g, t, "window", ParamValue::Float(4.0));
        int(g, t, resolution::PARAM_RESOLUTION, 2);
        int(g, t, resolution::PARAM_WIDTH, 4);
        int(g, t, resolution::PARAM_HEIGHT, 2);
        link(g, c, t, "input");
        (c, t)
    }

    #[test]
    fn rows_are_channels_and_columns_are_instants_without_new_textures() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, t) = setup(&mut g);
        let before = CREATED.with(std::cell::Cell::get);
        e.evaluate(g.graph(), 0.0, &[t]).unwrap();
        let img = e.read_rgba8(t).unwrap();
        // Only the newest column is recorded.
        assert_eq!(img.get_pixel(2, 0).0, [0, 0, 0, 0]);
        assert_eq!(img.get_pixel(3, 0).0, [64, 64, 64, 255]);
        assert_eq!(img.get_pixel(3, 1).0, [255, 255, 255, 255]);

        param(&mut g, c, "channels", ParamValue::Text("a = 1; b = 0".into()));
        for frame in 1..=5 {
            e.evaluate(g.graph(), frame as f32, &[t]).unwrap();
        }
        param(&mut g, c, "channels", ParamValue::Text("a = 0; b = 0.25".into()));
        e.evaluate(g.graph(), 6.0, &[t]).unwrap();
        let img = e.read_rgba8(t).unwrap();
        // The ring wrapped around: three older instants, then the newest on the right.
        let row = |y: u32| (0..4).map(|x| img.get_pixel(x, y).0[0]).collect::<Vec<u8>>();
        assert_eq!(row(0), [255, 255, 255, 0]);
        assert_eq!(row(1), [0, 0, 0, 64]);
        assert_eq!(CREATED.with(std::cell::Cell::get) - before, 1);

        let stats = e.channels(t);
        assert_eq!((stat(stats, "a_min"), stat(stats, "a_max"), stat(stats, "a_mean")), (0.0, 1.0, 0.75));
        assert_eq!(stat(stats, "b_max"), 0.25);

        // A new size is the only reason to create the texture again.
        int(&mut g, t, "samples", 8);
        e.evaluate(g.graph(), 7.0, &[t]).unwrap();
        assert_eq!(CREATED.with(std::cell::Cell::get) - before, 2);
    }
}
