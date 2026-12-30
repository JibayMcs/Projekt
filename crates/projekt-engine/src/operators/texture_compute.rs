//! `texture.compute`: WGSL compute shader written by the user, recompiled on every code change.
//!
//! The user code defines `fn compute(id: vec3<u32>)`, called for every pixel of the output or for
//! every element of `state`, in one or several passes per frame. The names it can use are those
//! of [`preamble`], added AFTER the code: the line numbers reported by naga are those of the
//! entered code.
//!
//! **State.** `state` is a storage buffer of `count` vec4, `previous` a copy of the image of the
//! previous frame. Both survive a change of code, valid or not. They restart from zero, with
//! `frame`, when `count` or the output size or format changes, and as long as `reset` is true.
//!
//! **Protection.** The loops are bounded (see `shader_guard.rs`); the passes of a frame share the
//! budget of iterations. Contract and limits: `docs/dev/td/compute.md`.

use projekt_graph::TextureFormat;

use crate::bindings::{Binding, BindingKind};
use crate::compute::ComputePipeline;
use crate::{Context, GpuState, NodeTexture, OpResult, Operator, Params, operator, wgpu_format};

/// Passes of one frame at most.
const MAX_PASSES: u32 = 16;
/// Bytes of an element of `state`.
const ELEMENT: u64 = 16;
/// Texture inputs, at the bindings 2 to 5.
const INPUTS: [&str; 4] = ["a", "b", "c", "d"];

/// What the engine declares around the user code.
fn preamble(format: wgpu::TextureFormat) -> String {
    let format = match format {
        wgpu::TextureFormat::Rgba8Unorm => "rgba8unorm",
        _ => "rgba16float",
    };
    PREAMBLE.replace("FORMAT", format)
}

/// projekt.counts = (frame, pass_index, pass_count, count),
/// projekt.grid = (elements per row, or 0 for a pass over the pixels; channel_count; 0; 0).
const PREAMBLE: &str = r#"
struct ProjektUniforms {
    p: array<vec4<f32>, 4>,
    c1: vec4<f32>,
    c2: vec4<f32>,
    clock: vec4<f32>,
    counts: vec4<u32>,
    grid: vec4<u32>,
};
@group(0) @binding(0) var<uniform> projekt: ProjektUniforms;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var a: texture_2d<f32>;
@group(0) @binding(3) var b: texture_2d<f32>;
@group(0) @binding(4) var c: texture_2d<f32>;
@group(0) @binding(5) var d: texture_2d<f32>;
@group(0) @binding(6) var previous: texture_2d<f32>;
@group(0) @binding(7) var output: texture_storage_2d<FORMAT, write>;
@group(0) @binding(8) var<storage, read_write> state: array<vec4<f32>>;
@group(0) @binding(9) var<storage, read> channels: array<f32>;

var<private> p1: f32;
var<private> p2: f32;
var<private> p3: f32;
var<private> p4: f32;
var<private> p5: f32;
var<private> p6: f32;
var<private> p7: f32;
var<private> p8: f32;
var<private> p9: f32;
var<private> p10: f32;
var<private> p11: f32;
var<private> p12: f32;
var<private> p13: f32;
var<private> p14: f32;
var<private> p15: f32;
var<private> p16: f32;
var<private> c1: vec4<f32>;
var<private> c2: vec4<f32>;
var<private> time: f32;
var<private> dt: f32;
var<private> resolution: vec2<f32>;
var<private> frame: u32;
var<private> pass_index: u32;
var<private> pass_count: u32;
var<private> count: u32;
var<private> channel_count: u32;

fn sample_texture(tex: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(tex, smp, uv, 0.0);
}

fn channel(i: u32) -> f32 {
    if (i >= projekt.grid.y) {
        return 0.0;
    }
    return channels[i];
}

@compute @workgroup_size(8, 8)
fn projekt_main(@builtin(global_invocation_id) thread: vec3<u32>) {
    var id = vec3<u32>(thread.xy, 0u);
    if (projekt.grid.x > 0u) {
        id = vec3<u32>(thread.y * projekt.grid.x + thread.x, 0u, 0u);
        if (thread.x >= projekt.grid.x || id.x >= projekt.counts.w) {
            return;
        }
    } else if (any(thread.xy >= vec2<u32>(projekt.clock.zw))) {
        return;
    }
    p1 = projekt.p[0].x;
    p2 = projekt.p[0].y;
    p3 = projekt.p[0].z;
    p4 = projekt.p[0].w;
    p5 = projekt.p[1].x;
    p6 = projekt.p[1].y;
    p7 = projekt.p[1].z;
    p8 = projekt.p[1].w;
    p9 = projekt.p[2].x;
    p10 = projekt.p[2].y;
    p11 = projekt.p[2].z;
    p12 = projekt.p[2].w;
    p13 = projekt.p[3].x;
    p14 = projekt.p[3].y;
    p15 = projekt.p[3].z;
    p16 = projekt.p[3].w;
    c1 = projekt.c1;
    c2 = projekt.c2;
    time = projekt.clock.x;
    dt = projekt.clock.y;
    resolution = projekt.clock.zw;
    frame = projekt.counts.x;
    pass_index = projekt.counts.y;
    pass_count = projekt.counts.z;
    count = projekt.counts.w;
    channel_count = projekt.grid.y;
    compute(id);
}
"#;

fn binding_kinds(format: wgpu::TextureFormat) -> [BindingKind; 10] {
    use BindingKind::{FilterableTexture as Texture, Sampler, Storage, StorageTexture, Uniform};
    [
        Uniform,
        Sampler,
        Texture,
        Texture,
        Texture,
        Texture,
        Texture,
        StorageTexture(format),
        Storage { read_only: false },
        Storage { read_only: true },
    ]
}

/// Compiles the user code. `passes` share the loop budget.
fn compile(device: &wgpu::Device, code: &str, format: wgpu::TextureFormat, passes: u32) -> Result<ComputePipeline, String> {
    let source = format!("{code}\n{}", preamble(format));
    ComputePipeline::compile_guarded_passes(device, "projekt.user_compute", &source, "projekt_main", &binding_kinds(format), passes)
        .map_err(|e| in_user_code(&e, code, &projekt_i18n::t!("engine.texture.compute.contract")))
}

/// An error located in the preamble comes from the user code all the same (missing `compute`,
/// wrong signature, brace left open): it is moved to the last line of the
/// code, with `hint`, a reminder of the contract. The others are returned as they are.
pub(crate) fn in_user_code(error: &str, code: &str, hint: &str) -> String {
    let last = code.lines().count().max(1);
    let mut message = "";
    for line in error.lines() {
        if let Some((_, text)) = line.split_once("error: ") {
            message = text.trim();
        } else if let Some(location) = line.trim().strip_prefix("┌─ ") {
            let row = location.rsplit(':').nth(1).and_then(|r| r.parse::<usize>().ok());
            if row.is_none_or(|r| r <= last) {
                break;
            }
            return format!("error: {message}. {hint}\n  ┌─ wgsl:{last}:1");
        }
    }
    error.to_string()
}

/// Elements of `state` the device accepts in one buffer.
fn max_elements(limits: &wgpu::Limits) -> u32 {
    #[allow(clippy::unnecessary_cast)] // the type of these limits differs between wgpu versions
    let bytes = (limits.max_storage_buffer_binding_size as u64).min(limits.max_buffer_size);
    u32::try_from(bytes / ELEMENT).unwrap_or(u32::MAX).max(1)
}

/// True if pass `pass` of `passes` runs over the elements of `state` rather than the pixels.
fn over_elements(grid: i32, pass: u32, passes: u32) -> bool {
    match grid {
        1 => true,
        2 => pass > 0,
        3 => pass + 1 < passes,
        _ => false,
    }
}

/// Elements per row of a pass over `count` elements. The threads form a square: a single row
/// would exceed the workgroups allowed per dimension.
fn row_length(count: u32) -> u32 {
    (f64::from(count).sqrt().ceil() as u32).next_multiple_of(8)
}

/// Texture that receives the copy of the output.
fn create_previous(device: &wgpu::Device, output: &NodeTexture) -> NodeTexture {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("projekt.compute.previous"),
        size: wgpu::Extent3d { width: output.width, height: output.height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu_format(output.format),
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    NodeTexture { texture, view, width: output.width, height: output.height, format: output.format }
}

/// What the state depends on: number of elements, size and format of the output.
type StateKey = (u32, u32, u32, TextureFormat);

#[derive(Default)]
struct Compute {
    /// Code, format and loop budget already attempted (successful or not).
    attempted: Option<(String, wgpu::TextureFormat, u32)>,
    compiled: Option<Result<ComputePipeline, String>>,
    buffers: GpuState,
    /// Copy of the output of the previous frame, only for a code that reads it.
    previous: Option<NodeTexture>,
    /// Key of the current state (`None`: it must restart before the next pass).
    started: Option<StateKey>,
    /// Frames computed since the last restart.
    frame: u32,
    /// Number of elements asked for, when the device allows fewer: `(asked, allowed)`.
    capped: Option<(u32, u32)>,
    gpu_bytes: u64,
}

impl Operator for Compute {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn warning(&self) -> Option<String> {
        let endless = self.compiled.as_ref().and_then(|c| c.as_ref().ok()?.loop_warning());
        endless.or_else(|| {
            self.capped.map(|(asked, max)| projekt_i18n::t!("engine.texture.compute.capped", asked = asked, max = max))
        })
    }

    fn gpu_bytes(&self) -> u64 {
        self.gpu_bytes
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let format = ctx.output_format();
        let code = ctx.params.text("code");
        let grid = ctx.params.int("grid");
        let passes = ctx.params.int("passes").clamp(1, MAX_PASSES as i32) as u32;
        let asked = ctx.params.int("count").max(1) as u32;
        let count = asked.min(max_elements(&ctx.device.limits()));
        self.capped = (count < asked).then_some((asked, count));
        // Noted before the compilation: a reset counts even while the code is invalid.
        let key = (count, output.width, output.height, output.format);
        if ctx.params.bool("reset") || self.started != Some(key) {
            self.started = None;
        }

        // By powers of two: moving `passes` does not compile again at each value.
        let sharing = passes.next_power_of_two();
        if self.attempted.as_ref().is_none_or(|(c, f, s)| *c != code || *f != format || *s != sharing) {
            self.compiled = Some(compile(ctx.device, &code, format, sharing));
            self.attempted = Some((code.clone(), format, sharing));
        }
        // Code in error: no pass runs, the last image and the state remain.
        let pipeline = match self.compiled.as_ref() {
            Some(Ok(p)) => p,
            Some(Err(e)) => return Err(e.clone()),
            None => return Ok(OpResult::Unchanged),
        };

        // Owned handles, so that the state is not borrowed while the passes are encoded.
        let state = self.buffers.storage_buffer(ctx.device, "state", u64::from(count) * ELEMENT).0.clone();
        let values: Vec<f32> = ctx.channels("channels").iter().map(|(_, v)| *v).collect();
        let capacity = values.len().next_power_of_two() as u64 * 4;
        let channels = self.buffers.storage_buffer(ctx.device, "channels", capacity).0.clone();
        if !values.is_empty() {
            ctx.queue.write_buffer(&channels, 0, bytemuck::cast_slice(&values));
        }
        let previous = code.contains("previous").then(|| {
            let kept = self.previous.take().filter(|t| (t.width, t.height, t.format) == (output.width, output.height, output.format));
            kept.unwrap_or_else(|| create_previous(ctx.device, output))
        });

        if self.started.is_none() {
            self.started = Some(key);
            self.frame = 0;
            ctx.encoder.clear_buffer(&state, 0, None);
            // The output may be a recycled texture, and a pass may write only some of its pixels.
            ctx.clear(&output.view, [0.0; 4]);
            if let Some(previous) = &previous {
                ctx.clear(&previous.view, [0.0; 4]);
            }
        } else {
            self.frame = self.frame.wrapping_add(1);
            if let Some(previous) = &previous {
                // The output still holds the image of the previous frame.
                ctx.encoder.copy_texture_to_texture(
                    output.texture.as_image_copy(),
                    previous.texture.as_image_copy(),
                    output.texture.size(),
                );
            }
        }
        let image_bytes = previous.as_ref().map_or(0, crate::texture_bytes_of);
        self.gpu_bytes = u64::from(count) * ELEMENT + capacity + image_bytes;

        let p = &ctx.params;
        let mut settings: Vec<f32> = (1..=16).map(|i| p.float(&format!("p{i}"))).collect();
        settings.extend(p.color("c1"));
        settings.extend(p.color("c2"));
        settings.extend([ctx.time, ctx.dt, output.width as f32, output.height as f32]);

        let views = INPUTS.map(|name| ctx.view_or_empty(name));
        let previous_view = previous.as_ref().map_or_else(|| ctx.resources.empty.clone(), |t| t.view.clone());
        let sampler = ctx.sampler().clone();
        for pass in 0..passes {
            let elements = over_elements(grid, pass, passes);
            let row = if elements { row_length(count) } else { 0 };
            let mut uniforms: Vec<u32> = settings.iter().map(|v| v.to_bits()).collect();
            uniforms.extend([self.frame, pass, passes, count, row, values.len() as u32, 0, 0]);
            let threads = if elements { [row, count.div_ceil(row)] } else { [output.width, output.height] };
            ctx.compute(
                pipeline,
                &[
                    Binding::Uniform(bytemuck::cast_slice(&uniforms)),
                    Binding::Sampler(&sampler),
                    Binding::Texture(&views[0]),
                    Binding::Texture(&views[1]),
                    Binding::Texture(&views[2]),
                    Binding::Texture(&views[3]),
                    Binding::Texture(&previous_view),
                    Binding::StorageTexture(&output.view),
                    Binding::Storage(&state),
                    Binding::Storage(&channels),
                ],
                [threads[0].div_ceil(8), threads[1].div_ceil(8), 1],
            );
        }
        self.previous = previous;
        Ok(OpResult::Image)
    }
}

operator!("texture.compute", Compute);

#[cfg(test)]
#[path = "texture_compute/tests.rs"]
mod tests;
