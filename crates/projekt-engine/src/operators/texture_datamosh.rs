//! `texture.datamosh`: datamoshing effect (keyframe removal).
//!
//! The operator keeps an accumulated "moshed" frame. On each frame, it is displaced by the
//! motion of the new frame (`mosh(p) = previous_mosh(p - d(p))`) instead of being
//! replaced by the input: pixels flow. `freeze` sets the blend between the current frame
//! (0: output = input, nothing is estimated) and the displaced frame (1: no keyframe anymore).
//!
//! The motion `d` comes from the "motion" input (output of the Video node: grid of cells
//! of 8 pixels, in video pixels, positive towards the right and down). Without this input, it
//! is estimated on the GPU on downsampled versions of the image, as a pyramid: a coarse
//! exhaustive search at 1/8 (±16 pixels), then, in "Motion quality" 1/4 (fine) mode, a
//! ±1 refinement at 1/4 around the doubled result. The 1/8 (fast) mode stops at the coarse level.
//! A 3x3 smoothing ends the estimation. The estimated vectors are in output pixels.
//!
//! Other settings: motion intensity and amplification, final blend with the real frame,
//! random injection of blocks of the current frame (macroblock glitch look) and
//! reset (reinjects a keyframe).

use std::rc::Rc;

use projekt_graph::TextureFormat;

use crate::compute::ComputePipeline;
use crate::gpu_state::GpuState;
use crate::bindings::{Binding, BindingKind};
use crate::{Context, Operator, OpResult, NodeTexture, Uniforms, header, operator};

/// Format of the estimated motion grids and the downsampled frames (compute storage, sampleable).
const FIELD_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// Downsample pass: image luminance by averaging `u.x` x `u.x` blocks. Writes (l, l, l, 1).
const DOWNSAMPLE: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var dest: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn downsample(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let k = i32(u.x);
    let dim = vec2<i32>(textureDimensions(source)) - vec2<i32>(1);
    let origin = vec2<i32>(id.xy) * k;
    var sum = 0.0;
    for (var j = 0; j < k; j++) {
        for (var i = 0; i < k; i++) {
            let c = textureLoad(source, clamp(origin + vec2<i32>(i, j), vec2<i32>(0), dim), 0);
            sum += dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        }
    }
    let l = sum / f32(k * k);
    textureStore(dest, vec2<i32>(id.xy), vec4<f32>(l, l, l, 1.0));
}
"#;

/// Header of the matching passes: uniform, downsampled current frame and previous frame.
/// `u.x` = cell side (output pixels), `u.z` = downsampling factor of the image read.
const MATCHING_HEADER: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var current: texture_2d<f32>;
@group(0) @binding(2) var previous: texture_2d<f32>;
"#;

/// Cost of a displacement `d` (downsampled pixels) of the 4 x 4 block at `origin`, and block
/// origin centered on a cell. Slight preference for small displacements (flat areas).
const COST: &str = r#"
fn cost(origin: vec2<i32>, d: vec2<i32>, dim: vec2<i32>) -> f32 {
    var sum = 0.0;
    for (var j = 0; j < 4; j++) {
        for (var i = 0; i < 4; i++) {
            let p = origin + vec2<i32>(i, j);
            let a = textureLoad(current, clamp(p, vec2<i32>(0), dim), 0).x;
            let c = textureLoad(previous, clamp(p - d, vec2<i32>(0), dim), 0).x;
            sum += abs(a - c);
        }
    }
    return sum / 16.0 + 0.0005 * f32(abs(d.x) + abs(d.y));
}

fn cell_origin(id: vec2<u32>, cell: f32, factor: f32) -> vec2<i32> {
    let center = (vec2<f32>(id) + 0.5) * cell / factor;
    return vec2<i32>(floor(center)) - vec2<i32>(2);
}
"#;

/// Coarse level (1/8 image): exhaustive search over [-r, r] downsampled pixels, `u.y` = r
/// (2, i.e. ±16 output pixels), `u.z` = 8. Writes the best displacement in downsampled pixels
/// (dx, dy, cost, 1), such that `current(p) ~ previous(p - d)`.
const COARSE: &str = r#"
@group(0) @binding(3) var dest: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn coarse(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let dim = vec2<i32>(textureDimensions(current)) - vec2<i32>(1);
    let origin = cell_origin(id.xy, u.x, u.z);
    let r = i32(u.y);
    var best = 1.0e9;
    var mv = vec2<i32>(0);
    for (var dy = -r; dy <= r; dy++) {
        for (var dx = -r; dx <= r; dx++) {
            let c = cost(origin, vec2<i32>(dx, dy), dim);
            if (c < best) {
                best = c;
                mv = vec2<i32>(dx, dy);
            }
        }
    }
    textureStore(dest, vec2<i32>(id.xy), vec4<f32>(f32(mv.x), f32(mv.y), best, 1.0));
}
"#;

/// Fine level (1/4 image): step 1 over ±1 around the seed (the doubled coarse result), in output
/// pixels (`u.z` = 4). `u.w` = 0 (fast mode): no refinement, the coarse result is multiplied by 8.
const REFINE: &str = r#"
@group(0) @binding(3) var coarse: texture_2d<f32>;
@group(0) @binding(4) var dest: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn refine(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(dest);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let c = vec2<i32>(id.xy);
    let g8 = vec2<i32>(round(textureLoad(coarse, c, 0).xy));
    if (u.w < 0.5) {
        textureStore(dest, c, vec4<f32>(f32(g8.x) * 8.0, f32(g8.y) * 8.0, 0.0, 1.0));
        return;
    }
    let dim = vec2<i32>(textureDimensions(current)) - vec2<i32>(1);
    let origin = cell_origin(id.xy, u.x, u.z);
    let seed = g8 * 2;
    var best = 1.0e9;
    var mv = seed;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let d = seed + vec2<i32>(i, j);
            let cc = cost(origin, d, dim);
            if (cc < best) {
                best = cc;
                mv = d;
            }
        }
    }
    textureStore(dest, c, vec4<f32>(f32(mv.x) * u.z, f32(mv.y) * u.z, best, 1.0));
}
"#;

/// 3x3 vector smoothing pass. `u.x` = strength (0: raw, 1: neighborhood average).
const SMOOTHING: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var raw: texture_2d<f32>;
@group(0) @binding(2) var dest: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn smooth_vectors(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = vec2<i32>(textureDimensions(dest));
    if (id.x >= u32(g.x) || id.y >= u32(g.y)) {
        return;
    }
    let c = vec2<i32>(id.xy);
    var sum = vec2<f32>(0.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            sum += textureLoad(raw, clamp(c + vec2<i32>(i, j), vec2<i32>(0), g - vec2<i32>(1)), 0).xy;
        }
    }
    let center = textureLoad(raw, c, 0).xy;
    textureStore(dest, c, vec4<f32>(mix(center, sum / 9.0, u.x), 0.0, 1.0));
}
"#;

const COPY: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    return textureSampleLevel(input, smp, in.uv, 0.0);
}
"#;

/// Moshed frame: displaced by the motion, with block injection and keyframe.
/// u.p = (freeze, motion factor, 0, injection probability); u.q = (uv scale x,
/// uv scale y, block side, keyframe); u.r.x = time; u.globals.yz = image size.
const MOSH: &str = r#"
fn hash_u32(x: u32) -> u32 {
    var h = x;
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    h = h * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return h;
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let cur = textureSampleLevel(input, smp, in.uv, 0.0);
    if (u.q.w > 0.5) {
        return cur;
    }
    let m = textureSampleLevel(motion, smp, in.uv, 0.0).xy * u.p.y * u.q.xy;
    let displaced = textureSampleLevel(mosh, smp, clamp(in.uv - m, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    var r = mix(cur, displaced, u.p.x);
    if (u.p.w > 0.0) {
        let block = vec2<u32>(floor(in.uv * u.globals.yz / u.q.z));
        let h = hash_u32(block.x + hash_u32(block.y + hash_u32(bitcast<u32>(u.r.x))));
        if (f32(h & 0xffffffu) / 16777216.0 < u.p.w) {
            r = cur;
        }
    }
    return r;
}
"#;

/// Output: moshed frame blended with the real frame (u.p.x = share of the real frame).
const OUTPUT: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let m = textureSampleLevel(mosh, smp, in.uv, 0.0);
    let cur = textureSampleLevel(input, smp, in.uv, 0.0);
    return mix(m, cur, u.p.x);
}
"#;

/// Estimated motion grids: coarse vectors (1/8), raw then smoothed.
struct Field {
    coarse: NodeTexture,
    raw: NodeTexture,
    smooth: NodeTexture,
}

impl Field {
    /// Grids of cells of `block` pixels for a `w` x `h` image.
    fn new(device: &wgpu::Device, w: u32, h: u32, block: u32) -> Self {
        let (gw, gh) = (w.div_ceil(block), h.div_ceil(block));
        Self {
            coarse: crate::create_texture(device, gw, gh, FIELD_FORMAT, "datamosh.coarse"),
            raw: crate::create_texture(device, gw, gh, FIELD_FORMAT, "datamosh.raw"),
            smooth: crate::create_texture(device, gw, gh, FIELD_FORMAT, "datamosh.smooth"),
        }
    }

    fn fits(&self, w: u32, h: u32, block: u32) -> bool {
        (self.raw.width, self.raw.height) == (w.div_ceil(block), h.div_ceil(block))
    }
}

/// Downsampled luminance of the current and previous frames, at a given factor.
struct Pair {
    current: NodeTexture,
    previous: NodeTexture,
}

/// Downsampled frames: at 1/8 (coarse search) and, in fine mode only, at 1/4 (refinement).
struct Downsampled {
    eighth: Pair,
    quarter: Option<Pair>,
}

impl Downsampled {
    fn new(device: &wgpu::Device, w: u32, h: u32, fine: bool) -> Self {
        let pair = |d: u32| Pair {
            current: crate::create_texture(
                device,
                w.div_ceil(d),
                h.div_ceil(d),
                FIELD_FORMAT,
                "datamosh.downsampled",
            ),
            previous: crate::create_texture(
                device,
                w.div_ceil(d),
                h.div_ceil(d),
                FIELD_FORMAT,
                "datamosh.downsampled",
            ),
        };
        Self {
            eighth: pair(8),
            quarter: fine.then(|| pair(4)),
        }
    }

    /// The 1/4 frames are only allocated in fine mode: a fast mode leaves them absent, and
    /// switching to fine mode recreates the whole set.
    fn fit(&self, w: u32, h: u32, fine: bool) -> bool {
        (!fine || self.quarter.is_some()) && self.dimensions_match(w, h)
    }

    fn dimensions_match(&self, w: u32, h: u32) -> bool {
        (
            self.eighth.current.width,
            self.eighth.current.height,
        ) == (w.div_ceil(8), h.div_ceil(8))
            && self.quarter.as_ref().is_none_or(|q| {
                (q.current.width, q.current.height) == (w.div_ceil(4), h.div_ceil(4))
            })
    }
}

/// Compute pipelines of the estimation: downsample, coarse, refine, smoothing.
struct EstimationPipelines {
    downsample: Rc<ComputePipeline>,
    coarse: Rc<ComputePipeline>,
    refine: Rc<ComputePipeline>,
    smoothing: Rc<ComputePipeline>,
}

/// Binding kinds of the coarse search: uniform, two images read, one grid written.
fn coarse_binding_kinds() -> [BindingKind; 4] {
    [
        BindingKind::Uniform,
        BindingKind::Texture,
        BindingKind::Texture,
        BindingKind::StorageTexture(wgpu::TextureFormat::Rgba16Float),
    ]
}

/// Binding kinds of the refinement: uniform, two images read, the coarse grid, one grid written.
fn refine_binding_kinds() -> [BindingKind; 5] {
    [
        BindingKind::Uniform,
        BindingKind::Texture,
        BindingKind::Texture,
        BindingKind::Texture,
        BindingKind::StorageTexture(wgpu::TextureFormat::Rgba16Float),
    ]
}

/// One uniform, one texture read, one storage texture: downsampling and smoothing.
fn filter_binding_kinds() -> [BindingKind; 3] {
    [
        BindingKind::Uniform,
        BindingKind::Texture,
        BindingKind::StorageTexture(wgpu::TextureFormat::Rgba16Float),
    ]
}

/// Downsamples `source` into `target` (luminance, average of blocks of `factor` pixels).
fn downsample(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &ComputePipeline,
    source: &wgpu::TextureView,
    target: &NodeTexture,
    factor: u32,
) {
    let u = [factor as f32, 0.0, 0.0, 0.0];
    let groups = [target.width.div_ceil(8), target.height.div_ceil(8), 1];
    pipeline.execute(
        device,
        encoder,
        &[
            Binding::Uniform(bytemuck::bytes_of(&u)),
            Binding::Texture(source),
            Binding::StorageTexture(&target.view),
        ],
        groups,
    );
}

/// Encodes the motion estimation between `previous` and `current` (full-resolution images,
/// same size) into `field.smooth`: `current(p) ~ previous(p - d)`, `d` in output pixels.
/// `fine`: refinement at 1/4; otherwise the motion stays at the 1/8 step (fast mode).
#[allow(clippy::too_many_arguments)]
fn encode_estimation(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    pipelines: &EstimationPipelines,
    current: &wgpu::TextureView,
    previous: &wgpu::TextureView,
    downsampled: &Downsampled,
    field: &Field,
    block: u32,
    fine: bool,
    smoothing: f32,
) {
    downsample(
        device,
        encoder,
        &pipelines.downsample,
        current,
        &downsampled.eighth.current,
        8,
    );
    downsample(
        device,
        encoder,
        &pipelines.downsample,
        previous,
        &downsampled.eighth.previous,
        8,
    );
    let groups = [
        field.raw.width.div_ceil(8),
        field.raw.height.div_ceil(8),
        1,
    ];

    // Coarse level: at 1/8, ±2 downsampled pixels.
    let u = [block as f32, 2.0, 8.0, 0.0];
    pipelines.coarse.execute(
        device,
        encoder,
        &[
            Binding::Uniform(bytemuck::bytes_of(&u)),
            Binding::Texture(&downsampled.eighth.current.view),
            Binding::Texture(&downsampled.eighth.previous.view),
            Binding::StorageTexture(&field.coarse.view),
        ],
        groups,
    );

    // Fine level: at 1/4, around the doubled coarse result (or the coarse result alone, in fast mode).
    let (c_fin, p_fin) = if let (true, Some(quarter)) = (fine, downsampled.quarter.as_ref()) {
        downsample(
            device,
            encoder,
            &pipelines.downsample,
            current,
            &quarter.current,
            4,
        );
        downsample(
            device,
            encoder,
            &pipelines.downsample,
            previous,
            &quarter.previous,
            4,
        );
        (&quarter.current.view, &quarter.previous.view)
    } else {
        (
            &downsampled.eighth.current.view,
            &downsampled.eighth.previous.view,
        )
    };
    let u = [block as f32, 0.0, 4.0, if fine { 1.0 } else { 0.0 }];
    pipelines.refine.execute(
        device,
        encoder,
        &[
            Binding::Uniform(bytemuck::bytes_of(&u)),
            Binding::Texture(c_fin),
            Binding::Texture(p_fin),
            Binding::Texture(&field.coarse.view),
            Binding::StorageTexture(&field.raw.view),
        ],
        groups,
    );

    let u = [smoothing, 0.0, 0.0, 0.0];
    pipelines.smoothing.execute(
        device,
        encoder,
        &[
            Binding::Uniform(bytemuck::bytes_of(&u)),
            Binding::Texture(&field.raw.view),
            Binding::StorageTexture(&field.smooth.view),
        ],
        groups,
    );
}

#[derive(Default)]
struct Datamosh {
    /// "mosh" histories (accumulated frame) and "input" (copy of the current input).
    state: GpuState,
    field: Option<Field>,
    downsampled: Option<Downsampled>,
}

impl Operator for Datamosh {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        if ctx.texture("input").is_none() {
            return Err(projekt_i18n::t!("engine.texture.image_input_unlinked"));
        }
        let output = ctx.output_texture()?;
        let (w, h, f) = (output.width, output.height, output.format);
        let output_view = output.view.clone();
        let input = ctx.view_or_empty("input");

        let p = &ctx.params;
        let (freeze, intensity, amplification) = (
            p.float("freeze"),
            p.float("intensity"),
            p.float("amplification"),
        );
        let (blend, injection, smoothing) =
            (p.float("blend"), p.float("injection"), p.float("smoothing"));
        let block = if p.int("block_size") == 1 {
            16u32
        } else {
            8
        };
        let fine = p.int("motion_quality") != 1;
        // Time dependence: `freeze` and `injection` are "per frame at 60 fps" rates.
        // For a different frame rate, they are scaled to the elapsed duration (`k` frames of 60 fps):
        // 1 - (1 - x)^k. A zero dt never advances the existing history (see the freeze below):
        // only the first pass remains, which keeps k = 1.
        let k = if ctx.dt > 0.0 { ctx.dt * 60.0 } else { 1.0 };
        let (freeze, injection) = (per_frame(freeze, k), per_frame(injection, k));

        let p_copy = ctx.pipeline("texture.datamosh.copy", &["input"], || {
            format!("{}{COPY}", header(&["input"]))
        })?;
        let names = ["input", "mosh", "motion"];
        let p_mosh = ctx.pipeline("texture.datamosh.mosh", &names, || {
            format!("{}{MOSH}", header(&names))
        })?;
        let output_names = ["mosh", "input"];
        let p_output = ctx.pipeline("texture.datamosh.output", &output_names, || {
            format!("{}{OUTPUT}", header(&output_names))
        })?;

        // All pipeline creations that can fail happen before the first write
        // (copy, estimation, mosh, output): an error leaves the histories intact, and
        // the next frame properly reads the previous frame.
        let external = ctx
            .texture("motion")
            .map(|t| (t.view.clone(), t.width, t.height));
        // Nothing to estimate if the motion is provided, or if the frame is not frozen (freeze 0: the
        // output is the input).
        let estimation = if external.is_none() && freeze > 0.0 {
            let coarse_kinds = coarse_binding_kinds();
            let refine_kinds = refine_binding_kinds();
            let filter_kinds = filter_binding_kinds();
            let downsample =
                ctx.compute_pipeline("texture.datamosh.downsample", "downsample", &filter_kinds, || {
                    DOWNSAMPLE.into()
                })?;
            let coarse =
                ctx.compute_pipeline("texture.datamosh.coarse", "coarse", &coarse_kinds, || {
                    format!("{MATCHING_HEADER}{COST}{COARSE}")
                })?;
            let refine = ctx.compute_pipeline("texture.datamosh.refine", "refine", &refine_kinds, || {
                format!("{MATCHING_HEADER}{COST}{REFINE}")
            })?;
            let smoothing_pipe =
                ctx.compute_pipeline("texture.datamosh.smooth", "smooth_vectors", &filter_kinds, || {
                    SMOOTHING.into()
                })?;
            Some(EstimationPipelines {
                downsample,
                coarse,
                refine,
                smoothing: smoothing_pipe,
            })
        } else {
            None
        };

        // Histories: the moshed frame and the copy of the input (to estimate the motion).
        let (hm, mosh_new) = self.state.history_texture(ctx.device, "mosh", w, h, f);
        let (mosh_prev, mosh_out) = (hm.previous().view.clone(), hm.write().view.clone());
        let (he, input_new) = self.state.history_texture(ctx.device, "input", w, h, f);
        let (input_prev, input_out) = (he.previous().view.clone(), he.write().view.clone());
        let key = ctx.params.bool("reset") || mosh_new || input_new;

        // Frozen time (dt = 0) on an existing history: a re-evaluation at the same instant (pause,
        // preview) must not make the image flow. The output reuses the already computed moshed frame,
        // without advancing either the history or the estimation. First pass, reset and
        // size change remain normal passes (`key`).
        if ctx.dt <= 0.0 && !key {
            let u = Uniforms::p([blend, 0.0, 0.0, 0.0]);
            ctx.draw(&p_output, &output_view, &u, &[&mosh_prev, &input]);
            return Ok(OpResult::Image);
        }

        ctx.draw(&p_copy, &input_out, &Uniforms::default(), &[&input]);

        if freeze <= 0.0 {
            // No motion to apply: the mosh takes the current frame again (no estimation).
            ctx.draw(&p_copy, &mosh_out, &Uniforms::default(), &[&input]);
        } else {
            // Motion: "motion" input (grid of cells of 8 video pixels, in
            // video pixels) or GPU estimation (vectors in output pixels).
            let (motion_view, scale) = if let Some((view, gw, gh)) = external {
                (view, [1.0 / (gw * 8) as f32, 1.0 / (gh * 8) as f32])
            } else {
                if !self.field.as_ref().is_some_and(|c| c.fits(w, h, block)) {
                    self.field = Some(Field::new(ctx.device, w, h, block));
                }
                if !self.downsampled.as_ref().is_some_and(|r| r.fit(w, h, fine)) {
                    self.downsampled = Some(Downsampled::new(ctx.device, w, h, fine));
                }
                let field = self.field.as_ref().expect("motion grid");
                let downsampled = self.downsampled.as_ref().expect("downsampled images");
                if !key {
                    let pipelines = estimation.as_ref().expect("estimation pipelines");
                    encode_estimation(
                        ctx.device,
                        &mut *ctx.encoder,
                        pipelines,
                        &input_out,
                        &input_prev,
                        downsampled,
                        field,
                        block,
                        fine,
                        smoothing,
                    );
                }
                (field.smooth.view.clone(), [1.0 / w as f32, 1.0 / h as f32])
            };

            let mut u = Uniforms {
                p: [freeze, intensity * amplification, 0.0, injection],
                q: [
                    scale[0],
                    scale[1],
                    block as f32,
                    if key { 1.0 } else { 0.0 },
                ],
                r: [ctx.time, 0.0, 0.0, 0.0],
                ..Default::default()
            };
            u.globals = [ctx.time, w as f32, h as f32, 0.0];
            ctx.draw(
                &p_mosh,
                &mosh_out,
                &u,
                &[&input, &mosh_prev, &motion_view],
            );
        }
        let u = Uniforms::p([blend, 0.0, 0.0, 0.0]);
        ctx.draw(&p_output, &output_view, &u, &[&mosh_out, &input]);

        // The written frame becomes the previous one (only after a successful evaluation).
        self.state
            .history_texture(ctx.device, "mosh", w, h, f)
            .0
            .swap();
        self.state
            .history_texture(ctx.device, "input", w, h, f)
            .0
            .swap();
        Ok(OpResult::Image)
    }
}

/// "Per frame at 60 fps" rate scaled to `k` frames of 60 fps: 1 - (1 - x)^k.
fn per_frame(x: f32, k: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powf(k)
}

operator!("texture.datamosh", Datamosh);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn pixel(e: &crate::Engine, n: NodeId, x: u32) -> u8 {
        e.read_rgba8(n).unwrap().get_pixel(x, 10).0[0]
    }

    /// Gradient -> datamosh, constant motion (red = 1: 8 video pixels, i.e. one pixel
    /// of the 64-pixel-wide output with an amplification of 8); `freeze` to be set.
    fn build_graph(with_motion: bool, freeze: f32) -> (History, NodeId, NodeId) {
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "texture.gradient");
        let dm = add_node(&mut g, "texture.datamosh");
        link(&mut g, source, dm, "input");
        if with_motion {
            let mv = add_node(&mut g, "texture.color");
            param(
                &mut g,
                mv,
                "color",
                ParamValue::Color([1.0, 0.0, 0.0, 1.0]),
            );
            link(&mut g, mv, dm, "motion");
        }
        param(&mut g, dm, "freeze", ParamValue::Float(freeze));
        param(&mut g, dm, "amplification", ParamValue::Float(8.0));
        (g, source, dm)
    }

    #[test]
    fn with_freeze_at_zero_the_output_is_the_input() {
        for with_motion in [true, false] {
            let Some(mut e) = engine() else { return };
            let (g, source, dm) = build_graph(with_motion, 0.0);
            for t in 0..4 {
                e.evaluate(g.graph(), t as f32, &[dm, source]).unwrap();
                assert!(e.error(dm).is_none(), "{:?}", e.error(dm));
                let (a, b) = (e.read_rgba8(source).unwrap(), e.read_rgba8(dm).unwrap());
                for (x, y) in a.as_raw().iter().zip(b.as_raw()) {
                    assert!(approx_eq(*x, *y), "frame {t}, motion {with_motion}: {x} != {y}");
                }
            }
        }
    }

    #[test]
    fn with_freeze_at_one_and_constant_motion_the_accumulated_image_moves() {
        let Some(mut e) = engine() else { return };
        let (g, source, dm) = build_graph(true, 1.0);
        e.evaluate(g.graph(), 0.0, &[dm, source]).unwrap();
        assert!(
            approx_eq(pixel(&e, dm, 20), pixel(&e, source, 20)),
            "first frame: keyframe"
        );
        e.evaluate(g.graph(), 1.0, &[dm]).unwrap();
        assert!(e.error(dm).is_none(), "{:?}", e.error(dm));
        let (s18, s19, s20) = (
            pixel(&e, source, 18),
            pixel(&e, source, 19),
            pixel(&e, source, 20),
        );
        assert!(
            approx_eq(pixel(&e, dm, 20), s19),
            "one pixel of offset: {} != {s19}",
            pixel(&e, dm, 20)
        );
        e.evaluate(g.graph(), 2.0, &[dm]).unwrap();
        assert!(
            approx_eq(pixel(&e, dm, 20), s18),
            "two pixels of offset: {} != {s18}",
            pixel(&e, dm, 20)
        );
        assert!(!approx_eq(pixel(&e, dm, 20), s20), "the image did not move");
    }

    #[test]
    fn reset_reinjects_the_keyframe() {
        let Some(mut e) = engine() else { return };
        let (mut g, source, dm) = build_graph(true, 1.0);
        for t in 0..3 {
            e.evaluate(g.graph(), t as f32, &[dm, source]).unwrap();
        }
        assert!(!approx_eq(pixel(&e, dm, 20), pixel(&e, source, 20)));
        param(&mut g, dm, "reset", ParamValue::Bool(true));
        e.evaluate(g.graph(), 3.0, &[dm, source]).unwrap();
        assert!(approx_eq(pixel(&e, dm, 20), pixel(&e, source, 20)));
    }

    /// Re-evaluation at the same instant (dt = 0): the moshed frame must not advance, like the
    /// other temporal nodes. Without the freeze, a constant motion would shift the image by one pass.
    #[test]
    fn at_zero_dt_the_moshed_image_does_not_flow() {
        let Some(mut e) = engine() else { return };
        let (g, source, dm) = build_graph(true, 1.0);
        e.evaluate(g.graph(), 0.0, &[dm, source]).unwrap();
        e.evaluate(g.graph(), 1.0, &[dm]).unwrap();
        assert!(e.error(dm).is_none(), "{:?}", e.error(dm));
        let before = e.read_rgba8(dm).unwrap();
        // Force the node to be re-evaluated without the time moving.
        e.set_ableton(None);
        e.evaluate(g.graph(), 1.0, &[dm]).unwrap();
        assert!(e.error(dm).is_none(), "{:?}", e.error(dm));
        let after = e.read_rgba8(dm).unwrap();
        assert!(
            before.as_raw().iter().zip(after.as_raw()).all(|(a, b)| approx_eq(*a, *b)),
            "the image flowed during a zero dt: pixel 20 {} -> {}",
            before.get_pixel(20, 10).0[0],
            after.get_pixel(20, 10).0[0]
        );
    }

    /// Same duration (1 s) evaluated at 30 fps and at 60 fps: same persistent image, within two levels.
    /// The source is a luminance ramp as a function of time; the motion is estimated
    /// as zero (uniform ramp), with no injection or blend with the real frame: only `freeze` acts.
    #[test]
    fn same_render_at_30_and_60_frames_per_second() {
        let Some(mut e) = engine() else { return };
        let mut results = Vec::new();
        for frame_rate in [30u32, 60] {
            let mut g = History::new(Graph::new());
            let source = add_node(&mut g, "texture.shader");
            param(
                &mut g,
                source,
                "code",
                ParamValue::Text(
                    "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { let v = 0.2 * t; return vec4<f32>(v, v, v, 1.0); }"
                        .into(),
                ),
            );
            let dm = add_node(&mut g, "texture.datamosh");
            link(&mut g, source, dm, "input");
            param(&mut g, dm, "freeze", ParamValue::Float(0.1));
            param(&mut g, dm, "injection", ParamValue::Float(0.0));
            param(&mut g, dm, "blend", ParamValue::Float(0.0));
            e.evaluate(g.graph(), 0.0, &[dm]).unwrap();
            for i in 1..=frame_rate {
                e.evaluate(g.graph(), i as f32 / frame_rate as f32, &[dm]).unwrap();
            }
            assert!(e.error(dm).is_none(), "{:?}", e.error(dm));
            results.push(e.read_rgba8(dm).unwrap().get_pixel(20, 10).0[0]);
        }
        let (a, b) = (results[0], results[1]);
        assert!(a.abs_diff(b) <= 2, "30 fps: {a}, 60 fps: {b}");
        assert!(a > 20, "the persistent image must follow the ramp: {a}");
    }

    #[test]
    fn per_frame_rates_compose_across_frame_rates() {
        for x in [0.05f32, 0.3, 0.9] {
            // Two frames of 1/120 s equal one frame of 1/60 s, two frames of 1/60 s equal 1/30 s.
            let half = per_frame(x, 0.5);
            assert!(((1.0 - half) * (1.0 - half) - (1.0 - x)).abs() < 1e-5, "{x}");
            let double = per_frame(x, 2.0);
            assert!(((1.0 - x) * (1.0 - x) - (1.0 - double)).abs() < 1e-5, "{x}");
        }
        assert!((per_frame(0.4, 1.0) - 0.4).abs() < 1e-6);
        assert_eq!(per_frame(0.0, 5.0), 0.0);
    }

    /// A pattern moving at constant speed (in pixels per second): after 1 s, the frame
    /// moshed at 30 fps and at 60 fps must stay close, because the motion estimated per frame is
    /// proportional to the frame duration and applied on every frame.
    #[test]
    fn a_moving_pattern_gives_the_same_render_at_30_and_60_frames_per_second() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(160, 112);
        let mut images = Vec::new();
        for frame_rate in [30u32, 60] {
            let mut g = History::new(Graph::new());
            let source = add_node(&mut g, "texture.shader");
            param(
                &mut g,
                source,
                "code",
                ParamValue::Text(
                    "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { let x = uv.x * 160.0 - 480.0 * t; let y = uv.y * 112.0; let v = 0.5 + 0.25 * sin(x * 0.21) + 0.25 * sin(x * 0.07 + y * 0.13); return vec4<f32>(v, v, v, 1.0); }"
                        .into(),
                ),
            );
            let dm = add_node(&mut g, "texture.datamosh");
            link(&mut g, source, dm, "input");
            param(&mut g, dm, "freeze", ParamValue::Float(0.5));
            param(&mut g, dm, "injection", ParamValue::Float(0.0));
            param(&mut g, dm, "blend", ParamValue::Float(0.0));
            param(&mut g, dm, "motion_quality", ParamValue::Int(0));
            e.evaluate(g.graph(), 0.0, &[dm]).unwrap();
            for i in 1..=frame_rate {
                e.evaluate(g.graph(), i as f32 / frame_rate as f32, &[dm]).unwrap();
            }
            assert!(e.error(dm).is_none(), "{:?}", e.error(dm));
            images.push(e.read_rgba8(dm).unwrap());
        }
        let (a, b) = (&images[0], &images[1]);
        let gap: f32 = a
            .as_raw()
            .iter()
            .zip(b.as_raw())
            .map(|(x, y)| f32::from(x.abs_diff(*y)) / 255.0)
            .sum::<f32>()
            / a.as_raw().len() as f32;
        assert!(gap < 0.12, "mean gap between 30 and 60 fps: {gap}");
    }

    #[test]
    fn fast_mode_does_not_allocate_the_quarter_images() {
        let Some(e) = engine() else { return };
        let fast = Downsampled::new(e.device(), 160, 112, false);
        assert!(fast.quarter.is_none());
        assert!(fast.fit(160, 112, false));
        assert!(!fast.fit(160, 112, true), "fine mode must recreate the 1/4 images");
        let refine = Downsampled::new(e.device(), 160, 112, true);
        assert!(refine.fit(160, 112, true) && refine.fit(160, 112, false));
        assert!(!refine.fit(320, 112, true));
    }

    #[test]
    fn without_a_motion_input_the_node_estimates_the_motion_and_works() {
        let Some(mut e) = engine() else { return };
        let (g, source, dm) = build_graph(false, 1.0);
        for t in 0..4 {
            e.evaluate(g.graph(), t as f32, &[dm, source]).unwrap();
            assert!(e.error(dm).is_none(), "{:?}", e.error(dm));
        }
        // Still image: estimated motion is zero, the image does not flow.
        assert!(approx_eq(pixel(&e, dm, 20), pixel(&e, source, 20)));
    }

    /// Reads an Rgba16Float texture as floats (4 per texel).
    fn read_rgba16f(e: &crate::Engine, t: &NodeTexture) -> Vec<f32> {
        let (w, h) = (t.width, t.height);
        let row = (w * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = e.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.field"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = e.device().create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        e.queue().submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        e.device()
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        rx.recv().unwrap().unwrap();
        let data = buffer.slice(..).get_mapped_range().unwrap();
        let mut v = Vec::new();
        for y in 0..h {
            for c in data[(y * row) as usize..][..(w * 8) as usize].chunks_exact(2) {
                v.push(crate::f16_to_f32(u16::from_le_bytes([c[0], c[1]])));
            }
        }
        v
    }

    /// "Pattern" image (four waves of varied directions and frequencies) shifted by `(dx, dy)`:
    /// `f(x - dx, y - dy)`. The frequencies are low: the dominant period, at the downsampled scale,
    /// stays larger than the search radius (beyond it, the matching confuses periods).
    /// A two-wave pattern would leave an ambiguous cost valley (aperture problem).
    fn pattern_texture(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        w: u32,
        h: u32,
        dx: i32,
        dy: i32,
    ) -> wgpu::TextureView {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test.pattern"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut bytes = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let (x, y) = ((x - dx) as f32, (y - dy) as f32);
                let s = 0.35 * (0.12 * x + 0.05 * y).sin()
                    + 0.3 * (-0.09 * x + 0.13 * y + 1.0).sin()
                    + 0.2 * (0.11 * x - 0.13 * y + 2.0).sin()
                    + 0.15 * (0.06 * x + 0.15 * y).cos();
                let v = (127.5 + 100.0 * s).clamp(0.0, 255.0) as u8;
                bytes.extend_from_slice(&[v, v, v, 255]);
            }
        }
        queue.write_texture(
            texture.as_image_copy(),
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        texture.create_view(&Default::default())
    }

    /// Estimation pipelines compiled as at runtime.
    fn test_pipelines(device: &wgpu::Device) -> EstimationPipelines {
        let (coarse_kinds, refine_kinds, filter_kinds) = (coarse_binding_kinds(), refine_binding_kinds(), filter_binding_kinds());
        EstimationPipelines {
            downsample: Rc::new(
                ComputePipeline::compile(device, "test.downsample", DOWNSAMPLE, "downsample", &filter_kinds)
                    .unwrap(),
            ),
            coarse: Rc::new(
                ComputePipeline::compile(
                    device,
                    "test.coarse",
                    &format!("{MATCHING_HEADER}{COST}{COARSE}"),
                    "coarse",
                    &coarse_kinds,
                )
                .unwrap(),
            ),
            refine: Rc::new(
                ComputePipeline::compile(
                    device,
                    "test.refine",
                    &format!("{MATCHING_HEADER}{COST}{REFINE}"),
                    "refine",
                    &refine_kinds,
                )
                .unwrap(),
            ),
            smoothing: Rc::new(
                ComputePipeline::compile(device, "test.smooth", SMOOTHING, "smooth_vectors", &filter_kinds)
                    .unwrap(),
            ),
        }
    }

    /// The estimation recovers known translations, at both block sizes, in fine mode
    /// (1/4) and in fast mode (1/8). Translations that are multiples of 8 pixels are exact; the
    /// others are only exact to within one 1/8 step (tolerance: 8 output pixels).
    #[test]
    fn gpu_estimation_recovers_a_known_translation() {
        let Some(e) = engine() else { return };
        let device = e.device();
        const W: u32 = 160;
        const H: u32 = 112;
        // Margin (output pixels): motion near the edge is not observable.
        const MARGIN: f32 = 32.0;
        let pipelines = test_pipelines(device);
        let previous = pattern_texture(device, e.queue(), W, H, 0, 0);
        let downsampled = Downsampled::new(device, W, H, true);
        for fine in [true, false] {
            for (block, (dx, dy)) in [
                (8u32, (8, -8)),
                (8, (-16, 8)),
                (8, (3, -2)),
                (16, (8, 8)),
                (16, (0, 0)),
            ] {
                let field = Field::new(device, W, H, block);
                let (gw, gh) = (W.div_ceil(block), H.div_ceil(block));
                let current = pattern_texture(device, e.queue(), W, H, dx, dy);
                let mut enc = device.create_command_encoder(&Default::default());
                encode_estimation(
                    device,
                    &mut enc,
                    &pipelines,
                    &current,
                    &previous,
                    &downsampled,
                    &field,
                    block,
                    fine,
                    // Without smoothing: we test the raw matching, cell by cell.
                    0.0,
                );
                e.queue().submit(Some(enc.finish()));
                let v = read_rgba16f(&e, &field.smooth);
                let exact = dx % 8 == 0 && dy % 8 == 0;
                let tol = if exact { 0.01 } else { 8.0 };
                let mut n = 0;
                for cy in 0..gh {
                    for cx in 0..gw {
                        let (px, py) =
                            ((cx * block + block / 2) as f32, (cy * block + block / 2) as f32);
                        if px < MARGIN
                            || px >= W as f32 - MARGIN
                            || py < MARGIN
                            || py >= H as f32 - MARGIN
                        {
                            continue;
                        }
                        let i = ((cy * gw + cx) * 4) as usize;
                        assert!(
                            (v[i] - dx as f32).abs() <= tol && (v[i + 1] - dy as f32).abs() <= tol,
                            "fine {fine}, block {block}, cell ({cx},{cy}): {:?} instead of {:?}",
                            (v[i], v[i + 1]),
                            (dx, dy)
                        );
                        n += 1;
                    }
                }
                assert!(n > 0);
            }
        }
    }

    /// Benchmark (ignored by default, `--ignored --nocapture`): GPU time of a 1080p estimation,
    /// median and mean over N passes bracketed by timestamp queries. The
    /// benchmark device is created here with `TIMESTAMP_QUERY_INSIDE_ENCODERS`; without this
    /// feature, the benchmark reports it and measures nothing.
    #[test]
    #[ignore]
    fn bench_estimation_1080p() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter =
            match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("BENCH: no adapter ({e})");
                    return;
                }
            };
        let required =
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        if !adapter.features().contains(required) {
            eprintln!(
                "BENCH: timestamp queries unavailable on {}",
                adapter.get_info().name
            );
            return;
        }
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("bench.datamosh"),
                required_features: required,
                ..Default::default()
            }))
            .expect("benchmark device");
        crate::gpu_errors::install_error_handler(&device);

        let (w, h, block) = (1920u32, 1080u32, 8u32);
        let pipelines = test_pipelines(&device);
        let previous = pattern_texture(&device, &queue, w, h, 0, 0);
        let current = pattern_texture(&device, &queue, w, h, 6, -4);
        let field = Field::new(&device, w, h, block);
        let downsampled = Downsampled::new(&device, w, h, true);
        const N: u32 = 100;
        let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("bench.queries"),
            ty: wgpu::QueryType::Timestamp,
            count: 2 * N,
        });
        let size = (2 * N) as u64 * 8;
        let resolved = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bench.resolved"),
            size: size,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bench.readback"),
            size: size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        for fine in [true, false] {
            // One warm-up pass, then N passes each bracketed by two timestamps.
            for pass in 0..2 {
                let mut enc = device.create_command_encoder(&Default::default());
                for i in 0..N {
                    if pass == 1 {
                        enc.write_timestamp(&queries, 2 * i);
                    }
                    encode_estimation(
                        &device,
                        &mut enc,
                        &pipelines,
                        &current,
                        &previous,
                        &downsampled,
                        &field,
                        block,
                        fine,
                        0.5,
                    );
                    if pass == 1 {
                        enc.write_timestamp(&queries, 2 * i + 1);
                    }
                }
                if pass == 1 {
                    enc.resolve_query_set(&queries, 0..2 * N, &resolved, 0);
                    enc.copy_buffer_to_buffer(&resolved, 0, &readback, 0, size);
                }
                queue.submit(Some(enc.finish()));
            }
            let (tx, rx) = std::sync::mpsc::channel();
            readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            rx.recv().unwrap().unwrap();
            let data = readback.slice(..).get_mapped_range().unwrap();
            let marks: Vec<u64> = data
                .chunks_exact(8)
                .map(|c| u64::from_le_bytes(c.try_into().unwrap()))
                .collect();
            drop(data);
            readback.unmap();
            let period = queue.get_timestamp_period() as f64;
            let mut ms: Vec<f64> = (0..N as usize)
                .map(|i| (marks[2 * i + 1] - marks[2 * i]) as f64 * period / 1e6)
                .collect();
            ms.sort_by(|a, b| a.total_cmp(b));
            let mean = ms.iter().sum::<f64>() / N as f64;
            let mode = if fine { "fine 1/4" } else { "fast 1/8" };
            eprintln!(
                "BENCH GPU estimation 1080p (block {block}, {mode}): median {:.3} ms, mean {mean:.3} ms, min {:.3} ms, max {:.3} ms",
                ms[ms.len() / 2],
                ms[0],
                ms[ms.len() - 1]
            );
        }
    }
}
