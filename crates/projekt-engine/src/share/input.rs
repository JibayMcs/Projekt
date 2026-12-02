//! Common part of the sharing inputs (`texture.ndi`, `texture.spout`): upload of the last frame
//! received by the dedicated thread, display into the output (fit, BGRA, opaque sources), and
//! the `fps` / `connected` channels.

use super::pixels::{Frame, PixelLayout};
use crate::files::{Fit, WGSL_FIT};
use crate::{Context, OpResult, Uniforms, header};

/// u.p = (scale x, scale y, swap red and blue, force opaque)
const DISPLAY: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let c = source_uv(in.uv, u.p.xy);
    if (!in_source(c)) {
        return vec4<f32>(0.0);
    }
    var s = textureSampleLevel(source, smp, c, 0.0);
    if (u.p.z > 0.5) {
        s = s.bgra;
    }
    if (u.p.w > 0.5) {
        s.a = 1.0;
    }
    return s;
}
"#;

struct Raw {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
    layout: PixelLayout,
    opaque: bool,
}

#[derive(PartialEq)]
struct Drawn {
    output: wgpu::Texture,
    scale: [u32; 2],
    sequence: u64,
}

/// Display state of one input node.
#[derive(Default)]
pub(crate) struct FrameInput {
    raw: Option<Raw>,
    /// Number of the frame in `raw` (0: none).
    pub sequence: u64,
    drawn: Option<Drawn>,
    last_output: Option<wgpu::Texture>,
    published: Option<[f32; 2]>,
}

impl FrameInput {
    /// Uploads a newly received frame.
    pub fn upload(&mut self, ctx: &Context<'_>, f: &Frame, sequence: u64) -> Result<(), String> {
        let max = ctx.device.limits().max_texture_dimension_2d;
        if f.width == 0 || f.height == 0 || f.width > max || f.height > max {
            return Err(projekt_i18n::t!("share.error.too_large", width = f.width, height = f.height, max = max));
        }
        if f.layout == PixelLayout::Yuyv || !f.complete() {
            return Err(projekt_i18n::t!("share.error.incomplete"));
        }
        if !self.raw.as_ref().is_some_and(|r| (r.width, r.height) == (f.width, f.height)) {
            let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.share.received"),
                size: wgpu::Extent3d { width: f.width, height: f.height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.raw = Some(Raw { texture, view, width: f.width, height: f.height, layout: f.layout, opaque: f.opaque });
        }
        let raw = self.raw.as_mut().unwrap();
        raw.layout = f.layout;
        raw.opaque = f.opaque;
        let row = f.row_bytes() as u32;
        ctx.queue.write_texture(
            raw.texture.as_image_copy(),
            &f.data[..(row * f.height) as usize],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(f.height) },
            wgpu::Extent3d { width: f.width, height: f.height, depth_or_array_layers: 1 },
        );
        self.sequence = sequence;
        Ok(())
    }

    /// Draws the uploaded frame into the output if it, the output or the fit changed. Returns
    /// true if it drew.
    pub fn draw(&mut self, ctx: &mut Context<'_>, new_frame: bool) -> Result<bool, String> {
        let output = ctx.output_texture()?;
        let Some(raw) = &self.raw else { return Ok(false) };
        let scale = Fit::from_int(ctx.params.int("fit")).scale((raw.width, raw.height), (output.width, output.height));
        let current = Drawn { output: output.texture.clone(), scale: [scale[0].to_bits(), scale[1].to_bits()], sequence: self.sequence };
        if !new_frame && self.drawn.as_ref() == Some(&current) {
            return Ok(false);
        }
        let pipeline = ctx.pipeline("share_display", &["source"], || format!("{}{}{}", header(&["source"]), WGSL_FIT, DISPLAY))?;
        let swap = f32::from(u8::from(raw.layout == PixelLayout::Bgra));
        let u = Uniforms::p([scale[0], scale[1], swap, f32::from(u8::from(raw.opaque))]);
        let source = raw.view.clone();
        ctx.draw(&pipeline, &output.view, &u, &[&source]);
        self.drawn = Some(current);
        Ok(true)
    }

    /// True once a frame has been drawn.
    pub fn shown(&self) -> bool {
        self.drawn.is_some()
    }

    /// Result of an evaluation: the image the first time a texture is drawn (the engine clears
    /// an image it thinks invalid), otherwise the channels `fps` and `connected` when they
    /// changed or a frame was drawn.
    pub fn finish(&mut self, output: &wgpu::Texture, drew: bool, channels: [f32; 2]) -> OpResult {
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

    /// Error path: published channels drop to zero first (an error keeps the previous ones),
    /// then the error.
    pub fn fail(&mut self, output: &wgpu::Texture, error: String) -> Result<OpResult, String> {
        if self.published.is_some_and(|c| c != [0.0, 0.0]) {
            return Ok(self.finish(output, false, [0.0, 0.0]));
        }
        self.last_output = Some(output.clone());
        Err(error)
    }
}
