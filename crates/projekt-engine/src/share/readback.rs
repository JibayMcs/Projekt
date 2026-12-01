//! Asynchronous GPU readback of the sharing outputs, without ever waiting on the GPU.
//!
//! On each evaluation, [`Readback::encode`] draws the input texture into an RGBA8 texture in the
//! layout asked for (RGBA, BGRA or YUYV, at the output size) and copies it into a free buffer
//! of a small ring, in the frame's encoder. The engine submits that encoder after the node. On
//! the next evaluation, [`Readback::collect`] requests the mapping of the buffers copied before
//! (their submission is done), polls the device without blocking and returns the newest mapped
//! frame. Latency: one or two frames; a frame is dropped when all buffers are in flight.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use super::pixels::{Frame, PixelLayout, yuv_coefficients};
use crate::{Context, FullscreenPipeline, Uniforms, header};

/// Number of readback buffers: one being written, one or two being mapped.
const SLOTS: usize = 3;

/// Source texture to the target layout. u.p = (layout: 0 RGBA, 1 BGRA, 2 YUYV, pixel width,
/// height, 0); u.q = (Kr, Kb, 0, 0).
const CONVERT: &str = r#"
fn luma(c: vec3<f32>) -> f32 {
    return u.q.x * c.r + (1.0 - u.q.x - u.q.y) * c.g + u.q.y * c.b;
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    if (u.p.x < 1.5) {
        let c = clamp(textureSampleLevel(source, smp, in.uv, 0.0), vec4<f32>(0.0), vec4<f32>(1.0));
        if (u.p.x > 0.5) {
            return c.bgra;
        }
        return c;
    }
    let x = floor(in.pos.x);
    let w = u.p.y;
    let v = in.pos.y / u.p.z;
    let x1 = min(2.0 * x + 1.0, w - 1.0);
    let c0 = clamp(textureSampleLevel(source, smp, vec2<f32>((2.0 * x + 0.5) / w, v), 0.0).rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let c1 = clamp(textureSampleLevel(source, smp, vec2<f32>((x1 + 0.5) / w, v), 0.0).rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let c = (c0 + c1) * 0.5;
    let ya = luma(c);
    let cb = (c.b - ya) / (2.0 * (1.0 - u.q.y));
    let cr = (c.r - ya) / (2.0 * (1.0 - u.q.x));
    return vec4<f32>(
        16.0 / 255.0 + luma(c0) * 219.0 / 255.0,
        128.0 / 255.0 + cb * 224.0 / 255.0,
        16.0 / 255.0 + luma(c1) * 219.0 / 255.0,
        128.0 / 255.0 + cr * 224.0 / 255.0,
    );
}
"#;

/// Mapping state written by the `map_async` callback.
const MAP_PENDING: u8 = 0;
const MAP_DONE: u8 = 1;
const MAP_FAILED: u8 = 2;

enum SlotState {
    Free,
    /// Copy encoded in a frame's encoder, submitted after the evaluation.
    Encoded,
    Mapping(Arc<AtomicU8>),
}

struct Slot {
    buffer: wgpu::Buffer,
    /// Pixel size and layout of the frame in the buffer.
    width: u32,
    height: u32,
    layout: PixelLayout,
    /// Padded bytes per row of the copy.
    stride: u32,
    sequence: u64,
    state: SlotState,
}

struct Target {
    view: wgpu::TextureView,
    texture: wgpu::Texture,
    texels: (u32, u32),
}

/// Ring of readback buffers of one output node (see the module documentation).
#[derive(Default)]
pub(crate) struct Readback {
    pipeline: Option<Rc<FullscreenPipeline>>,
    target: Option<Target>,
    slots: Vec<Slot>,
    sequence: u64,
    /// Sequence of the last frame returned by `collect`.
    returned: u64,
}

impl Readback {
    /// Maps the buffers copied by earlier evaluations, polls the device without blocking, and
    /// returns the newest frame read (older ones are dropped).
    pub fn collect(&mut self, device: &wgpu::Device) -> Option<Frame> {
        let mut requested = false;
        for slot in &mut self.slots {
            if matches!(slot.state, SlotState::Encoded) {
                let flag = Arc::new(AtomicU8::new(MAP_PENDING));
                let done = flag.clone();
                slot.buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                    done.store(if r.is_ok() { MAP_DONE } else { MAP_FAILED }, Ordering::Release);
                });
                slot.state = SlotState::Mapping(flag);
                requested = true;
            }
        }
        if requested || self.slots.iter().any(|s| matches!(s.state, SlotState::Mapping(_))) {
            let _ = device.poll(wgpu::PollType::Poll);
        }
        let mut newest: Option<Frame> = None;
        let mut newest_sequence = self.returned;
        for slot in &mut self.slots {
            let SlotState::Mapping(flag) = &slot.state else { continue };
            match flag.load(Ordering::Acquire) {
                MAP_PENDING => continue,
                MAP_DONE => {
                    if slot.sequence > newest_sequence {
                        let row = slot.layout.row_bytes(slot.width);
                        let data = slot.buffer.slice(..).get_mapped_range().ok().and_then(|view| {
                            super::pixels::compact_rows(&view, row, slot.stride as usize, slot.height as usize)
                        });
                        if let Some(data) = data {
                            newest_sequence = slot.sequence;
                            newest = Some(Frame { width: slot.width, height: slot.height, layout: slot.layout, opaque: false, data });
                        }
                    }
                    slot.buffer.unmap();
                }
                _ => {}
            }
            slot.state = SlotState::Free;
        }
        self.returned = newest_sequence;
        newest
    }

    /// Encodes the conversion of `source` to `layout` at `size` pixels and its copy into a free
    /// buffer. Returns false (frame dropped) when every buffer is in flight.
    pub fn encode(&mut self, ctx: &mut Context<'_>, source: &wgpu::TextureView, size: (u32, u32), layout: PixelLayout) -> Result<bool, String> {
        let (w, h) = size;
        let texels = layout.texels(w, h);
        let stride = (texels.0 * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let free = self.slots.iter().position(|s| matches!(s.state, SlotState::Free));
        let index = match free {
            Some(i) => i,
            None if self.slots.len() < SLOTS => {
                self.slots.push(new_slot(ctx.device, w, h, layout, stride));
                self.slots.len() - 1
            }
            None => return Ok(false),
        };
        if (self.slots[index].width, self.slots[index].height, self.slots[index].layout) != (w, h, layout) {
            self.slots[index] = new_slot(ctx.device, w, h, layout, stride);
        }
        if self.pipeline.is_none() {
            let src = format!("{}{}", header(&["source"]), CONVERT);
            let p = FullscreenPipeline::compile(ctx.device, "share_convert", &src, 1, wgpu::TextureFormat::Rgba8Unorm)?;
            self.pipeline = Some(Rc::new(p));
        }
        if self.target.as_ref().is_none_or(|t| t.texels != texels) {
            let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.share.convert"),
                size: wgpu::Extent3d { width: texels.0, height: texels.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.target = Some(Target { view, texture, texels });
        }
        let mode = match layout {
            PixelLayout::Rgba => 0.0,
            PixelLayout::Bgra => 1.0,
            PixelLayout::Yuyv => 2.0,
        };
        let (kr, kb) = yuv_coefficients(h);
        let u = Uniforms { p: [mode, w as f32, h as f32, 0.0], q: [kr, kb, 0.0, 0.0], ..Default::default() };
        let pipeline = self.pipeline.clone().unwrap();
        let target = self.target.as_ref().unwrap();
        let view = target.view.clone();
        ctx.draw(&pipeline, &view, &u, &[source]);
        self.sequence += 1;
        let slot = &mut self.slots[index];
        ctx.encoder.copy_texture_to_buffer(
            target.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &slot.buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: Some(texels.1) },
            },
            wgpu::Extent3d { width: texels.0, height: texels.1, depth_or_array_layers: 1 },
        );
        slot.sequence = self.sequence;
        slot.state = SlotState::Encoded;
        Ok(true)
    }
}

fn new_slot(device: &wgpu::Device, width: u32, height: u32, layout: PixelLayout, stride: u32) -> Slot {
    let rows = layout.texels(width, height).1;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("projekt.share.readback"),
        size: u64::from(stride) * u64::from(rows),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    Slot { buffer, width, height, layout, stride, sequence: 0, state: SlotState::Free }
}
