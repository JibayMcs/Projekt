//! `texture.video`: playback of a video file.
//!
//! - Decoding (NVDEC, VAAPI, D3D11VA or software, see `HwBackend::Auto`) runs in a dedicated
//!   thread (`projekt_video::Player`) that fills a bounded frame queue: the render thread
//!   never decodes, it only picks the frame to display.
//! - Live, it never waits for the decoder either, in any time mode: during an opening, a seek
//!   or when the decoder is late, the previous frame stays on screen. Only an offline rendering
//!   waits for the exact frame.
//! - Frames arrive as NV12 (8-bit 4:2:0) and are uploaded as two textures (Y as R8,
//!   UV as RG8); a shader converts them to RGB (stream matrix and range). Wider videos
//!   (hardware or software 10-bit HEVC, ProRes 4:2:2 / 4:4:4, H.264 4:2:2) arrive as
//!   `Yuv16`: 16-bit samples uploaded as-is (Y as RG8, interleaved UV as RGBA8,
//!   low and high bytes), reassembled and converted in the shader. No swscale to RGBA:
//!   that was the bottleneck measured at step 0 (docs/video-v3.md).
//! - The container's rotation and pixel aspect ratio are applied in the shader.
//! - "Motion vectors" option: second Texture output "motion" (RG16Float).
//! - Three time modes. **Free**: a clock owned by the node advances while playback is
//!   active. **Synced**: the position is a function of the project time (`time * speed +
//!   offset`); offline export waits for the wanted frame and is deterministic. Live, the node
//!   is not ready (see `Operator::ready`) until it shows that frame: a one-shot render
//!   (snapshot) evaluates again until then.
//!   **Ableton transport**: the position is a function of the transport of Live (`transport
//!   time * speed + offset`, the offset in seconds or in bars); a stopped transport freezes
//!   the image.
//! - A negative speed plays backwards: the player decodes by blocks, without a seek per frame,
//!   and keeps the decoded frames in a bounded cache in system memory (`cache_mb`), so that a
//!   short round trip decodes nothing again. Nothing of that cache is in GPU memory.

#[cfg(feature = "video")]
mod playing {
    use std::time::{Duration, Instant};

    use projekt_video::{FrameFormat, HwBackend, Player, YuvMatrix, VideoFrame};

    use crate::files::{Fit, WGSL_FIT, resolve_path};
    use crate::{Context, Operator, Params, OpResult, NodeTexture, Uniforms, header, operator};
    use projekt_graph::TextureFormat;

    /// Values of the `time_mode` parameter.
    const SYNCED: i32 = 1;
    const TRANSPORT: i32 = 2;

    /// Maximum wait for the wanted frame in an offline rendering.
    const OFFLINE_WAIT: Duration = Duration::from_secs(10);

    /// Shared YUV to RGB conversion: `y` in [0, 1], `cc` (U, V) centred on zero, already at
    /// the range's scale; `u.q.xy` = (Kr, Kb) of the matrix.
    const CONVERSION: &str = r#"
fn yuv_vers_rgb(y: f32, cc: vec2<f32>) -> vec3<f32> {
    let kr = u.q.x;
    let kb = u.q.y;
    let kg = 1.0 - kr - kb;
    let r = y + 2.0 * (1.0 - kr) * cc.y;
    let b = y + 2.0 * (1.0 - kb) * cc.x;
    let g = (y - kr * r - kb * b) / kg;
    return clamp(vec3<f32>(r, g, b), vec3<f32>(0.0), vec3<f32>(1.0));
}
// Coordinate in the source texture for the coordinate `c` of the displayed image: container
// rotation, matrix (a, b, c, d) of `u.r` around the centre.
fn tourner(c: vec2<f32>) -> vec2<f32> {
    let d = c - vec2<f32>(0.5);
    return vec2<f32>(u.r.x * d.x + u.r.y * d.y, u.r.z * d.x + u.r.w * d.y) + vec2<f32>(0.5);
}
"#;

    /// NV12 (8-bit, 4:2:0).
    // u.p = (scale x, scale y, full range (0 or 1), 0) ; u.q = (Kr, Kb, 0, 0) ; u.r = rotation
    const FRAGMENT: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let c0 = source_uv(in.uv, u.p.xy);
    if (!in_source(c0)) {
        return vec4<f32>(0.0);
    }
    let c = tourner(c0);
    var y = textureSampleLevel(luma, smp, c, 0.0).r;
    var cc = textureSampleLevel(chroma, smp, c, 0.0).rg - vec2<f32>(128.0 / 255.0);
    if (u.p.z < 0.5) {
        y = (y - 16.0 / 255.0) * (255.0 / 219.0);
        cc = cc * (255.0 / 224.0);
    }
    return vec4<f32>(yuv_vers_rgb(y, cc), 1.0);
}
"#;

    /// Wide video: 16-bit samples stored as bytes (see the module).
    // u.p = (scale x, scale y, full range, unit) ; u.q = (Kr, Kb, 0, 0) ; u.r = rotation
    const FRAGMENT_16: &str = r#"
fn brut_y(p: vec2<i32>) -> f32 {
    let t = textureLoad(luma, p, 0);
    return round(t.r * 255.0) + 256.0 * round(t.g * 255.0);
}
fn brut_uv(p: vec2<i32>) -> vec2<f32> {
    let t = textureLoad(chroma, p, 0);
    return vec2<f32>(round(t.r * 255.0) + 256.0 * round(t.g * 255.0), round(t.b * 255.0) + 256.0 * round(t.a * 255.0));
}
fn luma_bilineaire(c: vec2<f32>) -> f32 {
    let d = vec2<f32>(textureDimensions(luma));
    let p = c * d - vec2<f32>(0.5);
    let f = fract(p);
    let i = vec2<i32>(floor(p));
    let m = vec2<i32>(d) - vec2<i32>(1);
    let a = brut_y(clamp(i, vec2<i32>(0), m));
    let b = brut_y(clamp(i + vec2<i32>(1, 0), vec2<i32>(0), m));
    let e = brut_y(clamp(i + vec2<i32>(0, 1), vec2<i32>(0), m));
    let g = brut_y(clamp(i + vec2<i32>(1, 1), vec2<i32>(0), m));
    return mix(mix(a, b, f.x), mix(e, g, f.x), f.y);
}
fn chroma_bilineaire(c: vec2<f32>) -> vec2<f32> {
    let d = vec2<f32>(textureDimensions(chroma));
    let p = c * d - vec2<f32>(0.5);
    let f = fract(p);
    let i = vec2<i32>(floor(p));
    let m = vec2<i32>(d) - vec2<i32>(1);
    let a = brut_uv(clamp(i, vec2<i32>(0), m));
    let b = brut_uv(clamp(i + vec2<i32>(1, 0), vec2<i32>(0), m));
    let e = brut_uv(clamp(i + vec2<i32>(0, 1), vec2<i32>(0), m));
    let g = brut_uv(clamp(i + vec2<i32>(1, 1), vec2<i32>(0), m));
    return mix(mix(a, b, f.x), mix(e, g, f.x), f.y);
}
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let c0 = source_uv(in.uv, u.p.xy);
    if (!in_source(c0)) {
        return vec4<f32>(0.0);
    }
    let c = clamp(tourner(c0), vec2<f32>(0.0), vec2<f32>(1.0));
    // Values brought back to the 8-bit scale (16 to 235 in limited range).
    let echelle = 256.0 / u.p.w;
    var y = luma_bilineaire(c) * echelle;
    var cc = chroma_bilineaire(c) * echelle - vec2<f32>(128.0);
    if (u.p.z < 0.5) {
        y = (y - 16.0) / 219.0;
        cc = cc / 224.0;
    } else {
        y = y / 255.0;
        cc = cc / 255.0;
    }
    return vec4<f32>(yuv_vers_rgb(y, cc), 1.0);
}
"#;

    /// Layout of the current frame's textures.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Layout {
        Nv12,
        Yuv16,
    }

    /// Bytes of the planes of a frame, as created by `upload`: NV12 is R8 (luma) and RG8 (chroma),
    /// the 16-bit layout is RG8 and RGBA8.
    fn planes_bytes(layout: Layout, width: u32, height: u32, chroma_width: u32, chroma_height: u32) -> u64 {
        let (luma, chroma) = match layout {
            Layout::Nv12 => (1, 2),
            Layout::Yuv16 => (2, 4),
        };
        crate::texture_bytes(width, height, 1, luma) + crate::texture_bytes(chroma_width, chroma_height, 1, chroma)
    }

    struct Planes {
        luma: wgpu::Texture,
        luma_view: wgpu::TextureView,
        chroma: wgpu::Texture,
        chroma_view: wgpu::TextureView,
        width: u32,
        height: u32,
        chroma_width: u32,
        chroma_height: u32,
        layout: Layout,
    }

    /// Measured frame rate: frames displayed per second, over one-second windows.
    struct FrameRateMeter {
        start: Instant,
        count: u32,
        value: f32,
    }

    impl FrameRateMeter {
        fn new_frame() -> Self {
            Self { start: Instant::now(), count: 0, value: 0.0 }
        }

        fn image(&mut self) {
            self.count += 1;
            let elapsed_s = self.start.elapsed().as_secs_f32();
            if elapsed_s >= 1.0 {
                self.value = self.count as f32 / elapsed_s;
                self.count = 0;
                self.start = Instant::now();
            }
        }
    }

    #[derive(PartialEq)]
    struct Draw {
        output: wgpu::Texture,
        scale: [u32; 2],
        pts: Option<u64>,
        plane: u64,
    }

    pub struct Video {
        player: Option<Player>,
        /// File and accelerator of the current player.
        opened: Option<(std::path::PathBuf, i32, bool)>,
        planes: Option<Planes>,
        /// Texture set number (changes when they are recreated).
        plane: u64,
        /// Free-mode clock: elapsed seconds of video, and last measured instant.
        clock: f64,
        last_instant: Option<Instant>,
        /// Last displayed position (kept while paused).
        last_position: Option<f64>,
        /// Transport time (seconds) when Ableton was last playing: kept while it is stopped.
        transport_time: Option<f64>,
        frame_rate: FrameRateMeter,
        drawn: Option<Draw>,
        /// Synced mode: the frame of the wanted position has not arrived yet.
        behind: bool,
        /// Range of the current frame (for the shader).
        full_range: bool,
        /// Layout and conversion parameters of the current frame.
        unit: f32,
        matrix: YuvMatrix,
        /// Rotation (degrees, counter-clockwise) and pixel aspect ratio.
        rotation: i32,
        sar: f64,
        /// "Motion" output: RG16Float texture owned by the operator.
        motion: Option<NodeTexture>,
        info: Option<String>,
    }

    impl Default for Video {
        fn default() -> Self {
            Self {
                player: None,
                opened: None,
                planes: None,
                plane: 0,
                clock: 0.0,
                last_instant: None,
                last_position: None,
                transport_time: None,
                frame_rate: FrameRateMeter::new_frame(),
                drawn: None,
                behind: false,
                full_range: false,
                unit: 256.0,
                matrix: YuvMatrix::default(),
                rotation: 0,
                sar: 1.0,
                motion: None,
                info: None,
            }
        }
    }

    fn accelerator(choice: i32) -> HwBackend {
        match choice {
            1 => HwBackend::Cuda,
            2 => HwBackend::D3d11va,
            3 => HwBackend::Vaapi,
            4 => HwBackend::Software,
            _ => HwBackend::Auto,
        }
    }

    fn accelerator_name(b: HwBackend) -> String {
        match b {
            HwBackend::Cuda => "NVDEC (CUDA)".to_string(),
            HwBackend::D3d11va => "D3D11VA".to_string(),
            HwBackend::Vaapi => "VAAPI".to_string(),
            HwBackend::Software => projekt_i18n::t!("engine.video.accelerator_software"),
            HwBackend::Auto => "auto".to_string(),
        }
    }

    impl Video {
        fn upload(&mut self, ctx: &Context<'_>, f: &VideoFrame) -> Result<(), String> {
            let (layout, l, h) = match f.format {
                FrameFormat::Nv12 => (Layout::Nv12, f.width, f.height),
                FrameFormat::Yuv16 => (Layout::Yuv16, f.width, f.height),
                FrameFormat::Rgba => return Err(projekt_i18n::t!("engine.video.not_yuv")),
            };
            let (lc, hc) = match layout {
                Layout::Nv12 => (l.div_ceil(2), h.div_ceil(2)),
                Layout::Yuv16 => (f.uv_width, f.uv_height),
            };
            let same_layout = |p: &Planes| {
                (p.width, p.height, p.chroma_width, p.chroma_height, p.layout) == (l, h, lc, hc, layout)
            };
            if !self.planes.as_ref().is_some_and(same_layout) {
                let max = ctx.device.limits().max_texture_dimension_2d;
                if l > max || h > max {
                    return Err(projekt_i18n::t!("engine.video.too_large", width = l, height = h, max = max));
                }
                let create = |width, height, format, label| {
                    ctx.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d { width: width, height: height, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                    })
                };
                let (fl, fc) = match layout {
                    Layout::Nv12 => (wgpu::TextureFormat::R8Unorm, wgpu::TextureFormat::Rg8Unorm),
                    // Low and high bytes of each 16-bit sample.
                    Layout::Yuv16 => (wgpu::TextureFormat::Rg8Unorm, wgpu::TextureFormat::Rgba8Unorm),
                };
                let luma = create(l, h, fl, "projekt.video.y");
                let chroma = create(lc, hc, fc, "projekt.video.uv");
                self.planes = Some(Planes {
                    luma_view: luma.create_view(&Default::default()),
                    chroma_view: chroma.create_view(&Default::default()),
                    luma,
                    chroma,
                    width: l,
                    height: h,
                    chroma_width: lc,
                    chroma_height: hc,
                    layout,
                });
                self.plane += 1;
            }
            let p = self.planes.as_ref().unwrap();
            let (bytes_y, bytes_uv) = match layout {
                Layout::Nv12 => (1u32, 2u32),
                Layout::Yuv16 => (2, 4),
            };
            let size_y = (l * h * bytes_y) as usize;
            if f.data.len() < size_y + (lc * hc * bytes_uv) as usize {
                return Err(projekt_i18n::t!("engine.video.incomplete_frame"));
            }
            let (y, uv) = f.data.split_at(size_y);
            ctx.queue.write_texture(
                p.luma.as_image_copy(),
                y,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(l * bytes_y), rows_per_image: Some(h) },
                wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
            );
            ctx.queue.write_texture(
                p.chroma.as_image_copy(),
                uv,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(lc * bytes_uv), rows_per_image: Some(hc) },
                wgpu::Extent3d { width: lc, height: hc, depth_or_array_layers: 1 },
            );
            self.full_range = f.full_range;
            self.unit = f.unit;
            self.matrix = f.matrix;
            Ok(())
        }

        /// Uploads the frame's motion field (RG16Float, one texel per cell).
        fn upload_motion(&mut self, ctx: &Context<'_>, f: &VideoFrame) {
            let Some(field) = &f.motion else { return };
            let (l, h) = (field.width, field.height);
            if self.motion.as_ref().is_none_or(|t| (t.width, t.height) != (l, h)) {
                let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("projekt.video.motion"),
                    size: wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rg16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let view = texture.create_view(&Default::default());
                // The format is indicative: the texture is RG16Float (see `secondary_textures`).
                self.motion = Some(NodeTexture { texture, view, width: l, height: h, format: TextureFormat::Rgba16Float });
            }
            let t = self.motion.as_ref().unwrap();
            ctx.queue.write_texture(
                t.texture.as_image_copy(),
                &field.to_f16(),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(l * 4), rows_per_image: Some(h) },
                wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
            );
        }

        /// Display size of the source: pixel aspect ratio and rotation applied.
        fn display_size(&self, width: u32, height: u32) -> (u32, u32) {
            let l = (width as f64 * self.sar.max(1e-3)).round().max(1.0) as u32;
            if self.rotation % 180 == 90 { (height, l) } else { (l, height) }
        }

        /// Rotation matrix (a, b, c, d) of the shader: see `rotate_uv`.
        fn rotation_matrix(&self) -> [f32; 4] {
            match self.rotation.rem_euclid(360) {
                90 => [0.0, -1.0, 1.0, 0.0],
                180 => [-1.0, 0.0, 0.0, -1.0],
                270 => [0.0, 1.0, -1.0, 0.0],
                _ => [1.0, 0.0, 0.0, 1.0],
            }
        }

        /// Wanted position in the video (seconds), according to the time mode.
        fn position(&mut self, ctx: &Context<'_>, duration: f64) -> f64 {
            let playing = ctx.params.bool("playing");
            let speed = ctx.params.float("speed") as f64;
            let offset = ctx.params.float("offset") as f64;
            let time_mode = ctx.params.int("time_mode");
            let now = Instant::now();
            let dt = self.last_instant.map_or(0.0, |t| now.duration_since(t).as_secs_f64());
            self.last_instant = Some(now);
            let mut pos = if time_mode == SYNCED || time_mode == TRANSPORT {
                match (playing, self.last_position) {
                    // While paused, the position stays where it was.
                    (false, Some(p)) => p,
                    _ if time_mode == SYNCED => ctx.time as f64 * speed + offset,
                    _ => self.transport_position(ctx, speed, offset),
                }
            } else {
                if playing {
                    self.clock += dt * speed;
                }
                offset + self.clock
            };
            if duration > 0.0 {
                pos = if ctx.params.bool("loop") { pos.rem_euclid(duration) } else { pos.clamp(0.0, duration) };
            }
            pos.max(0.0)
        }

        /// Position of the "Ableton transport" mode: the transport time (position in quarter
        /// notes at the current tempo) times the speed, with the offset in seconds or bars added.
        /// Without Ableton, or before it ever sends its transport, the transport time is 0.
        fn transport_position(&mut self, ctx: &Context<'_>, speed: f64, offset: f64) -> f64 {
            let link = ctx.ableton.filter(|s| s.transport().received_at.is_some());
            let (time, bar) = match link {
                Some(s) => {
                    let t = s.transport();
                    let quarter = 60.0 / f64::from(t.bpm).max(1.0);
                    let now = s.position() * quarter;
                    let time = match (t.playing, self.transport_time) {
                        (false, Some(held)) => held,
                        _ => now,
                    };
                    self.transport_time = Some(time);
                    (time, t.bar_len() * quarter)
                }
                // Link lost: the image stays. 4/4 at 120 BPM if it never was there.
                None => (self.transport_time.unwrap_or(0.0), 2.0),
            };
            let offset = if ctx.params.int("offset_unit") == 1 { offset * bar } else { offset };
            time * speed + offset
        }

        fn info_text(&self) -> Option<String> {
            let l = self.player.as_ref()?;
            let Some(i) = l.info() else {
                return l.error().is_none().then(|| projekt_i18n::t!("engine.video.opening"));
            };
            let frame_rate = if self.frame_rate.value > 0.0 { format!("{:.1}", self.frame_rate.value) } else { "--".into() };
            let mut t = projekt_i18n::t!(
                "engine.video.info",
                accelerator = accelerator_name(i.backend),
                width = i.width,
                height = i.height,
                codec = i.codec,
                frame_rate = frame_rate,
                source_rate = format!("{:.2}", i.fps)
            );
            if let Some(p) = &self.planes
                && p.layout == Layout::Yuv16
            {
                t.push_str(&format!(" | YUV 16 bits, chroma {}x{}", p.chroma_width, p.chroma_height));
            }
            if i.rotation != 0 {
                t.push_str(&format!(" | rotation {} deg", i.rotation));
            }
            if i.motion {
                t.push_str(&projekt_i18n::t!("engine.video.info_motion"));
            }
            if !i.notes.is_empty() {
                t.push_str(&format!("\n{}", i.notes.join(" ; ")));
            }
            Some(t)
        }
    }

    impl Operator for Video {
        fn time_dependent(&self, params: &Params<'_>) -> bool {
            // Opening and the arrival of the first frames happen in the decoding thread.
            params.bool("playing")
                || params.int("time_mode") != 0
                || self.player.as_ref().is_some_and(|l| l.is_opening() || l.current().is_none())
        }

        fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
            let output = ctx.output_texture()?;
            let file = ctx.params.text("file");
            if file.trim().is_empty() {
                self.player = None;
                self.opened = None;
                self.planes = None;
                self.info = None;
                self.behind = false;
                ctx.clear(&output.view, [0.0; 4]);
                self.drawn = None;
                return Ok(OpResult::Image);
            }
            let path = resolve_path(&file, ctx.project_folder);
            let hw_choice = ctx.params.int("acceleration");
            let want_motion = ctx.params.bool("motion_vectors");
            if self.opened.as_ref() != Some(&(path.clone(), hw_choice, want_motion)) {
                // Same file (only the accelerator or the vectors change): playback
                // resumes at the position where it was.
                let same_file = self.opened.as_ref().is_some_and(|(c, _, _)| *c == path);
                let resume = self.last_position;
                self.player = Some(Player::open_with(path.clone(), accelerator(hw_choice), want_motion));
                self.opened = Some((path, hw_choice, want_motion));
                self.planes = None;
                self.drawn = None;
                self.clock = if same_file { resume.unwrap_or(0.0) - ctx.params.float("offset") as f64 } else { 0.0 };
                self.last_instant = None;
                self.last_position = if same_file { resume } else { None };
                self.frame_rate = FrameRateMeter::new_frame();
                self.motion = None;
                self.transport_time = None;
            }
            if !want_motion {
                self.motion = None;
            }
            let time_mode = ctx.params.int("time_mode");
            // Offline, the modes driven by a time wait for the frame, so that two exports give the
            // same frames. Live, nothing ever waits for the decoder.
            let locked = ctx.offline() && (time_mode == SYNCED || time_mode == TRANSPORT);
            let duration = self.player.as_ref().map_or(0.0, |l| l.duration());
            let position = self.position(ctx, duration);
            self.last_position = Some(position);

            let player = self.player.as_mut().unwrap();
            player.set_looping(ctx.params.bool("loop"));
            player.set_cache_budget((ctx.params.int("cache_mb").max(0) as u64) << 20);
            player.set_reverse(ctx.params.float("speed") < 0.0);
            // Offline, the engine waits for the wanted frame (opening included).
            let new_frame = player.advance_to(position, locked.then_some(OFFLINE_WAIT));
            self.behind = time_mode == SYNCED && !player.is_settled();
            if let Some(e) = player.error() {
                let e = e.to_string();
                self.info = None;
                return Err(e);
            }
            if new_frame {
                self.frame_rate.image();
            }
            // The current frame stays in the player: it is uploaded without copying.
            let player = self.player.take().unwrap();
            if let Some(i) = player.info() {
                (self.rotation, self.sar) = (i.rotation, i.sar);
            }
            let uploaded = match player.current() {
                Some(f) if new_frame => {
                    self.upload_motion(ctx, f);
                    self.upload(ctx, f)
                }
                _ => Ok(()),
            };
            let pts = player.current().and_then(|f| f.pts_seconds).map(|s| (s * 1e6) as u64);
            self.player = Some(player);
            uploaded?;
            self.info = self.info_text();
            let Some(p) = &self.planes else {
                // No frame yet (opening in progress): transparent output.
                return Ok(OpResult::Unchanged);
            };
            let fit = Fit::from_int(ctx.params.int("fit"));
            let scale = fit.scale(self.display_size(p.width, p.height), (output.width, output.height));
            let current = Draw {
                output: output.texture.clone(),
                scale: [scale[0].to_bits(), scale[1].to_bits()],
                pts,
                plane: self.plane,
            };
            if !new_frame && self.drawn.as_ref() == Some(&current) {
                return Ok(OpResult::Unchanged);
            }
            let wide = p.layout == Layout::Yuv16;
            let pipeline = ctx.pipeline(if wide { "texture.video.16" } else { "texture.video" }, &["luma", "chroma"], || {
                let fragment = if wide { FRAGMENT_16 } else { FRAGMENT };
                format!("{}{}{}{}", header(&["luma", "chroma"]), WGSL_FIT, CONVERSION, fragment)
            })?;
            let (kr, kb) = self.matrix.coefficients();
            let u = Uniforms {
                p: [scale[0], scale[1], f32::from(self.full_range), if wide { self.unit } else { 256.0 }],
                q: [kr, kb, 0.0, 0.0],
                r: self.rotation_matrix(),
                ..Default::default()
            };
            ctx.draw(&pipeline, &output.view, &u, &[&p.luma_view, &p.chroma_view]);
            self.drawn = Some(current);
            Ok(OpResult::Image)
        }

        fn info(&self) -> Option<String> {
            self.info.clone()
        }

        /// Ready as soon as a frame can be displayed (in synced mode, the frame of the wanted
        /// position), or on error (no waiting possible), or without a file: as long as the decoder
        /// has not delivered it, the node is not.
        fn ready(&self) -> bool {
            match &self.player {
                Some(l) if l.error().is_none() => self.planes.is_some() && !self.behind,
                _ => true,
            }
        }

        fn secondary_textures(&self) -> Vec<(String, NodeTexture)> {
            self.motion.iter().map(|t| ("motion".to_string(), t.clone())).collect()
        }

        /// The Y and UV planes of the frame. The motion field is a secondary texture, counted there.
        fn gpu_bytes(&self) -> u64 {
            self.planes.as_ref().map_or(0, |p| planes_bytes(p.layout, p.width, p.height, p.chroma_width, p.chroma_height))
        }
    }

    #[cfg(test)]
    mod planes_bytes_tests {
        use super::*;

        #[test]
        fn planes_bytes_follow_the_layout() {
            // 1920x1080 NV12: full luma at 1 byte, half-size chroma at 2 bytes.
            assert_eq!(planes_bytes(Layout::Nv12, 1920, 1080, 960, 540), 1920 * 1080 + 960 * 540 * 2);
            // 16-bit layout: 2 bytes of luma, 4 bytes of chroma.
            assert_eq!(planes_bytes(Layout::Yuv16, 64, 36, 32, 18), 64 * 36 * 2 + 32 * 18 * 4);
        }
    }

    operator!("texture.video", Video);
}

/// Without the `video` feature, the node type exists (projects open) but reads nothing.
#[cfg(not(feature = "video"))]
mod playing {
    use crate::{Context, Operator, OpResult, operator};

    #[derive(Default)]
    struct Video;

    impl Operator for Video {
        fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
            let output = ctx.output_texture()?;
            ctx.clear(&output.view, [0.0; 4]);
            Err(projekt_i18n::t!("engine.video.not_compiled"))
        }
    }

    operator!("texture.video", Video);
}

#[cfg(all(test, feature = "video"))]
mod tests {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};

    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-video-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// `testsrc2` pattern generated by the `ffmpeg` binary (nothing heavy in the repository). `None`
    /// if ffmpeg is missing: the test is then skipped.
    fn test_pattern(d: &Path, name: &str, size: &str, fps: u32, seconds: u32) -> Option<PathBuf> {
        let output = d.join(name);
        let codec = |c: &str| {
            Command::new("ffmpeg")
                .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"])
                .arg(format!("testsrc2=size={size}:rate={fps}"))
                .args(["-t", &seconds.to_string(), "-c:v", c, "-pix_fmt", "yuv420p"])
                .args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"])
                .args(["-g", "15"])
                .arg(&output)
                .status()
                .is_ok_and(|s| s.success())
        };
        // libx264 if available, otherwise MPEG-4 part 2 (always present).
        if codec("libx264") || codec("mpeg4") { Some(output) } else { None }
    }

    fn video_node(g: &mut History, file: &Path, acceleration: i32, synced: bool, l: i32, h: i32) -> NodeId {
        let n = add_node(g, "texture.video");
        param(g, n, "file", ParamValue::Text(file.to_string_lossy().into_owned()));
        param(g, n, "acceleration", ParamValue::Int(acceleration));
        param(g, n, "time_mode", ParamValue::Int(synced as i32));
        param(g, n, "loop", ParamValue::Bool(false));
        param(g, n, "tex_resolution", ParamValue::Int(2));
        param(g, n, "tex_width", ParamValue::Int(l));
        param(g, n, "tex_height", ParamValue::Int(h));
        param(g, n, "tex_format", ParamValue::Int(1)); // 8-bit RGBA: exact comparisons
        n
    }

    #[test]
    fn test_pattern_is_decoded_and_converted_to_rgb() {
        let Some(mut e) = engine() else { return };
        e.set_offline(true);
        let d = folder("pattern");
        let Some(video) = test_pattern(&d, "pattern.mp4", "320x180", 30, 2) else {
            eprintln!("test skipped: ffmpeg not found");
            return;
        };
        // Reference: first frame converted by ffmpeg (BT.709, limited range).
        let reference = d.join("ref.png");
        let ok = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
            .arg(&video)
            .args(["-frames:v", "1", "-vf", "scale=in_color_matrix=bt709:in_range=tv:out_range=pc:flags=accurate_rnd+full_chroma_int,format=rgb24"])
            .arg(&reference)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok, "ffmpeg did not extract the reference image");
        let expected = image::open(&reference).unwrap().to_rgba8();

        for (acceleration, name) in [(0, "auto"), (4, "software")] {
            let mut g = History::new(Graph::new());
            let n = video_node(&mut g, &video, acceleration, true, 320, 180);
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            assert_eq!(e.error(n), None, "accelerator {name}");
            let read = e.read_rgba8(n).unwrap();
            assert_eq!(read.dimensions(), (320, 180));
            // Mean difference per channel: ffmpeg's chroma conversion (bicubic) differs
            // a little from our bilinear filtering, especially on pattern edges.
            let total: u64 = read
                .enumerate_pixels()
                .map(|(x, y, p)| (0..3).map(|i| p.0[i].abs_diff(expected.get_pixel(x, y).0[i]) as u64).sum::<u64>())
                .sum();
            let mean = total as f64 / (320.0 * 180.0 * 3.0);
            assert!(mean < 4.0, "mean difference {mean:.2} with accelerator {name}");
            // The pattern is not uniform.
            let first = read.get_pixel(0, 0).0;
            assert!(read.pixels().any(|p| p.0[..3].iter().zip(&first).any(|(a, b)| a.abs_diff(*b) > 40)));
            // The node info reports accelerator, resolution and frame rate.
            let info = e.info(n).expect("node info");
            assert!(info.contains("320x180") && info.contains("i/s"), "{info}");
            eprintln!("{name}: mean difference {mean:.2}; {info}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// Reads the synced node's image at instant `t`.
    fn image_at(e: &mut crate::Engine, g: &History, n: NodeId, t: f32) -> image::RgbaImage {
        e.evaluate(g.graph(), t, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        e.read_rgba8(n).unwrap()
    }

    #[test]
    fn synced_mode_is_deterministic() {
        let Some(mut a) = engine() else { return };
        let mut b = engine().unwrap();
        a.set_offline(true);
        b.set_offline(true);
        let d = folder("synced");
        let Some(video) = test_pattern(&d, "synced.mp4", "160x90", 30, 3) else {
            eprintln!("test skipped: ffmpeg not found");
            return;
        };
        let instants: Vec<f32> = (0..=14).map(|i| i as f32 * 0.1).collect();
        for acceleration in [0, 4] {
            let mut g = History::new(Graph::new());
            let n = video_node(&mut g, &video, acceleration, true, 160, 90);
            // Sequential playback (frame by frame export): one frame per instant.
            let sequence: Vec<_> = instants.iter().map(|t| image_at(&mut a, &g, n, *t)).collect();
            // Another engine, another order: jumps backwards then forwards (seek).
            let mut order: Vec<usize> = (0..instants.len()).rev().collect();
            order.rotate_left(5);
            for i in order {
                let img = image_at(&mut b, &g, n, instants[i]);
                assert!(img == sequence[i], "t = {}: different image (accelerator {acceleration})", instants[i]);
            }
            // Same instant requested again: same image.
            assert!(image_at(&mut b, &g, n, 0.7) == sequence[7]);
            assert!(image_at(&mut b, &g, n, 0.7) == sequence[7]);
            // Images do vary with time (pattern counter).
            assert!(sequence[0] != sequence[10], "the video does not advance");
            assert!(sequence[3] != sequence[4]);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn negative_speed_plays_backwards() {
        let Some(mut e) = engine() else { return };
        e.set_offline(true);
        let d = folder("reverse");
        let Some(video) = test_pattern(&d, "reverse.mp4", "160x90", 25, 2) else {
            eprintln!("test skipped: ffmpeg not found");
            return;
        };
        let mut g = History::new(Graph::new());
        let n = video_node(&mut g, &video, 4, true, 160, 90);
        // Middle of each of the first 40 frames.
        let instants: Vec<f32> = (0..40).map(|i| (i as f32 + 0.5) / 25.0).collect();
        let forward: Vec<_> = instants.iter().map(|t| image_at(&mut e, &g, n, *t)).collect();
        // Speed -1 from the end of the same stretch: the same images, last first.
        let mut e = engine().unwrap();
        e.set_offline(true);
        param(&mut g, n, "speed", ParamValue::Float(-1.0));
        param(&mut g, n, "offset", ParamValue::Float(40.0 / 25.0));
        for (i, t) in instants.iter().enumerate() {
            let img = image_at(&mut e, &g, n, *t);
            assert!(img == forward[39 - i], "t = {t}: not frame {}", 39 - i);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn transport_mode_follows_a_simulated_ableton_clock() {
        let Some(mut e) = engine() else { return };
        let d = folder("transport");
        let Some(video) = test_pattern(&d, "transport.mp4", "160x90", 25, 4) else {
            eprintln!("test skipped: ffmpeg not found");
            return;
        };
        // Wait for the frames: this test is about the position.
        e.set_offline(true);
        let mut g = History::new(Graph::new());
        let n = video_node(&mut g, &video, 4, true, 160, 90);
        // Reference images, at positions in seconds (synced mode, project time).
        let positions = [0.02, 1.02, 1.52, 2.02, 3.02];
        let reference: Vec<_> = positions.iter().map(|t| image_at(&mut e, &g, n, *t)).collect();
        assert!(reference.windows(2).all(|w| w[0] != w[1]));
        param(&mut g, n, "time_mode", ParamValue::Int(2));
        param(&mut g, n, "offset", ParamValue::Float(0.02));

        let t0 = Instant::now();
        let mut time = 0.0;
        let mut at = |e: &mut crate::Engine, g: &History, playing: bool, beats: f32, later_ms: u64| {
            let message = msg_transport(playing, 120.0, beats, 4, 4);
            e.set_ableton(Some(simulated_ableton(t0, &[(Duration::ZERO, message)], Duration::from_millis(later_ms))));
            // The project time plays no part in this mode.
            time += 0.37;
            image_at(e, g, n, time)
        };
        // 120 BPM: a quarter note lasts 0.5 s.
        assert!(at(&mut e, &g, true, 2.0, 0) == reference[1]);
        // Extrapolated 500 ms later.
        assert!(at(&mut e, &g, true, 2.0, 500) == reference[2]);
        // Stopped: the image is frozen, even if Live moves its play head.
        assert!(at(&mut e, &g, false, 6.0, 0) == reference[2]);
        assert!(at(&mut e, &g, false, 0.0, 0) == reference[2]);
        // Playing again, further.
        assert!(at(&mut e, &g, true, 6.0, 0) == reference[4]);

        // Speed 2: 1 s of transport is 2 s of video.
        param(&mut g, n, "speed", ParamValue::Float(2.0));
        assert!(at(&mut e, &g, true, 2.0, 0) == reference[3]);
        // Offset in bars: one bar of 4/4 at 120 BPM is 2 s.
        param(&mut g, n, "speed", ParamValue::Float(1.0));
        param(&mut g, n, "offset_unit", ParamValue::Int(1));
        param(&mut g, n, "offset", ParamValue::Float(0.51));
        assert!(at(&mut e, &g, true, 0.0, 0) == reference[1]);
        assert!(at(&mut e, &g, true, 2.0, 0) == reference[3]);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn free_mode_without_file_and_missing_file() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.video");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None); // no file: transparent output
        param(&mut g, n, "file", ParamValue::Text("/missing/x.mp4".into()));
        for i in 0..200 {
            e.evaluate(g.graph(), i as f32 * 0.01, &[n]).unwrap();
            if e.error(n).is_some() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the open error is never reported");
    }

    fn ffmpeg_ok(args: &[&str]) -> bool {
        Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(args)
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Generates a `testsrc2` pattern with the given encoding options; `None` if ffmpeg or
    /// the encoder is missing.
    fn encoded_pattern(d: &Path, name: &str, size: &str, fps: u32, seconds: f32, encoding: &[&str]) -> Option<PathBuf> {
        let output = d.join(name);
        let source = format!("testsrc2=size={size}:rate={fps}");
        let t = seconds.to_string();
        let mut args = vec!["-f", "lavfi", "-i", &source, "-t", &t];
        args.extend_from_slice(encoding);
        args.extend_from_slice(&["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"]);
        let path = output.to_string_lossy().into_owned();
        args.push(&path);
        ffmpeg_ok(&args).then_some(output)
    }

    const HEVC_10: &[&str] =
        &["-c:v", "libx265", "-preset", "ultrafast", "-x265-params", "log-level=error", "-pix_fmt", "yuv420p10le", "-profile:v", "main10"];
    const PRORES_422: &[&str] = &["-c:v", "prores_ks", "-profile:v", "3", "-pix_fmt", "yuv422p10le"];
    const H264_8: &[&str] = &["-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p"];

    /// Reference image: first frame decoded by ffmpeg (automatic rotation included),
    /// scaled to `l` x `h` in RGB (BT.709, limited to full range).
    fn reference_rgb(video: &Path, d: &Path, l: u32, h: u32) -> image::RgbaImage {
        let png = d.join(format!("ref-{l}x{h}.png"));
        let filter = format!("scale={l}:{h}:in_color_matrix=bt709:in_range=tv:out_range=pc:flags=area+accurate_rnd+full_chroma_int,format=rgb24");
        assert!(ffmpeg_ok(&["-i", video.to_str().unwrap(), "-frames:v", "1", "-vf", &filter, png.to_str().unwrap()]), "ffmpeg reference");
        image::open(&png).unwrap().to_rgba8()
    }

    /// Mean difference per channel between the averages of `block`-pixel blocks: insensitive
    /// to filtering, sensitive to colours, orientation and element placement.
    fn block_diff(a: &image::RgbaImage, b: &image::RgbaImage, block: u32) -> f64 {
        assert_eq!(a.dimensions(), b.dimensions());
        let (l, h) = a.dimensions();
        let (mut total, mut count) = (0.0, 0);
        for by in 0..h / block {
            for bx in 0..l / block {
                let average = |img: &image::RgbaImage| {
                    let mut m = [0.0f64; 3];
                    for y in 0..block {
                        for x in 0..block {
                            let p = img.get_pixel(bx * block + x, by * block + y).0;
                            for c in 0..3 {
                                m[c] += f64::from(p[c]);
                            }
                        }
                    }
                    m.map(|v| v / f64::from(block * block))
                };
                let (ma, mb) = (average(a), average(b));
                total += (0..3).map(|c| (ma[c] - mb[c]).abs()).sum::<f64>();
                count += 3;
            }
        }
        total / f64::from(count)
    }

    #[test]
    fn uhd_10_bit_and_prores_videos_are_converted_to_rgb() {
        let Some(mut e) = engine() else { return };
        e.set_offline(true);
        let d = folder("uhd-formats");
        let cases: [(&str, &str, &[&str], &str); 3] = [
            ("hevc10.mp4", "HEVC Main 10", HEVC_10, "YUV 16 bits"),
            ("prores.mov", "ProRes 422", PRORES_422, "YUV 16 bits"),
            ("h264.mp4", "H.264 8 bits", H264_8, ""),
        ];
        for (file, name, encoding, expected_info) in cases {
            let Some(video) = encoded_pattern(&d, file, "3840x2160", 24, 0.25, encoding) else {
                eprintln!("{name}: test skipped (ffmpeg or encoder missing)");
                continue;
            };
            let reference = reference_rgb(&video, &d, 960, 540);
            for (acceleration, accel) in [(0, "auto"), (4, "software")] {
                let mut g = History::new(Graph::new());
                let n = video_node(&mut g, &video, acceleration, true, 960, 540);
                e.evaluate(g.graph(), 0.0, &[n]).unwrap();
                assert_eq!(e.error(n), None, "{name} ({accel})");
                let read = e.read_rgba8(n).unwrap();
                let diff = block_diff(&read, &reference, 30);
                let info = e.info(n).unwrap_or("").to_string();
                eprintln!("{name} ({accel}): mean difference {diff:.2}; {info}");
                assert!(diff < 6.0, "{name} ({accel}): mean difference {diff:.2} with ffmpeg\n{info}");
                assert!(info.contains("3840x2160") && info.contains(expected_info), "{info}");
                // The pattern is not uniform (the pixels do come from the video).
                let first = read.get_pixel(0, 0).0;
                assert!(read.pixels().any(|p| p.0[..3].iter().zip(&first).any(|(a, b)| a.abs_diff(*b) > 40)));
            }
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn container_rotation_is_applied() {
        let Some(mut e) = engine() else { return };
        e.set_offline(true);
        let d = folder("rotation");
        // Top half red, bottom half blue.
        let base = d.join("base.mp4");
        if !ffmpeg_ok(&[
            "-f", "lavfi", "-i", "color=c=red:size=320x90:rate=25", "-f", "lavfi", "-i", "color=c=blue:size=320x90:rate=25",
            "-filter_complex", "[0][1]vstack", "-t", "0.4", "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
            "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv", base.to_str().unwrap(),
        ]) {
            eprintln!("test skipped: ffmpeg or libx264 missing");
            return;
        }
        for angle in ["90", "180", "270"] {
            let rotated = d.join(format!("rotated{angle}.mp4"));
            if !ffmpeg_ok(&["-display_rotation", angle, "-i", base.to_str().unwrap(), "-c", "copy", rotated.to_str().unwrap()]) {
                eprintln!("test skipped: ffmpeg without -display_rotation");
                return;
            }
            let (l, h) = if angle == "180" { (320, 180) } else { (180, 320) };
            let reference = reference_rgb(&rotated, &d, l, h);
            let mut g = History::new(Graph::new());
            let n = video_node(&mut g, &rotated, 4, true, l as i32, h as i32);
            param(&mut g, n, "fit", ParamValue::Int(2)); // stretch: the whole image displayed
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            assert_eq!(e.error(n), None);
            let read = e.read_rgba8(n).unwrap();
            let diff = block_diff(&read, &reference, 10);
            assert!(diff < 12.0, "rotation {angle}: mean difference {diff:.2} with ffmpeg's automatic rotation");
            assert!(e.info(n).unwrap().contains(&format!("rotation {angle}")));
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn motion_output_is_exposed_with_the_option() {
        let Some(mut e) = engine() else { return };
        e.set_offline(true);
        let d = folder("motion");
        let video = d.join("mv.mp4");
        // A pattern that scrolls 10 pixels to the right every frame.
        if !ffmpeg_ok(&[
            "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25", "-f", "lavfi", "-i", "color=c=gray:size=320x180:rate=25",
            "-filter_complex", "[1][0]overlay=x='10*n':y=40:eval=frame,crop=320:180:0:0", "-t", "1", "-c:v", "libx264", "-preset", "medium",
            "-bf", "0", "-g", "50", "-pix_fmt", "yuv420p", video.to_str().unwrap(),
        ]) {
            eprintln!("test skipped: ffmpeg or libx264 missing");
            return;
        }
        let mut g = History::new(Graph::new());
        let n = video_node(&mut g, &video, 0, true, 320, 180);
        // Option disabled: the "motion" output has no texture.
        e.evaluate(g.graph(), 0.2, &[n]).unwrap();
        assert!(e.port_texture(n, "motion").is_none());
        assert!(e.port_texture(n, "output").is_some());
        // Enabled: RG16Float texture, one 8-pixel cell per texel, spread over the image.
        param(&mut g, n, "motion_vectors", ParamValue::Bool(true));
        for i in 1..=8 {
            e.evaluate(g.graph(), 0.2 + i as f32 / 25.0, &[n]).unwrap();
        }
        assert_eq!(e.error(n), None);
        let info = e.info(n).unwrap();
        assert!(info.contains("logiciel") && info.contains("vecteurs de mouvement"), "{info}");
        let tex = e.port_texture(n, "motion").expect("motion output");
        assert_eq!(tex.texture.format(), wgpu::TextureFormat::Rg16Float);
        assert_eq!((tex.width, tex.height), (40, 23));
        let (l, h, values) = e.read_rg16f(n, "motion").unwrap();
        assert_eq!((l, h), (40, 23));
        let moving: Vec<f32> = values.chunks_exact(2).filter(|v| v[0] != 0.0 || v[1] != 0.0).map(|v| v[0]).collect();
        assert!(moving.len() > 20, "{} moving cells", moving.len());
        let average = moving.iter().sum::<f32>() / moving.len() as f32;
        assert!(average > 3.0, "mean horizontal displacement {average:.2} (expected towards +10)");
        // The main output stays the image: it is not overwritten by the motion field.
        assert_eq!(e.size(n), Some((320, 180)));

        // A downstream node connected to the "motion" port receives the field, not the image.
        let m = add_node(&mut g, "texture.mix");
        g.apply(projekt_graph::Command::Connect { from: (n, "motion".into()), to: (m, "a".into()) }).unwrap();
        g.apply(projekt_graph::Command::Connect { from: (n, "motion".into()), to: (m, "b".into()) }).unwrap();
        param(&mut g, m, "factor", ParamValue::Float(0.0));
        param(&mut g, m, "tex_format", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.2 + 8.0 / 25.0, &[m]).unwrap();
        let img = e.read_rgba8(m).unwrap();
        // Red = horizontal displacement (saturated), blue = 0, alpha = 1 (RG16Float).
        assert!(img.pixels().any(|p| p.0[0] > 200 && p.0[2] == 0 && p.0[3] == 255));
        let _ = std::fs::remove_dir_all(d);
    }

    /// Long looped playback in the node (free mode): no error, the image advances,
    /// and the jump from the last to the first turn does not blank the display.
    #[test]
    fn node_loop_chains_without_a_gap() {
        let Some(mut e) = engine() else { return };
        e.set_offline(true);
        let d = folder("loop");
        let Some(video) = encoded_pattern(&d, "loop.mp4", "160x90", 25, 1.0, H264_8) else {
            eprintln!("test skipped: ffmpeg missing");
            return;
        };
        let mut g = History::new(Graph::new());
        let n = video_node(&mut g, &video, 4, true, 160, 90);
        param(&mut g, n, "loop", ParamValue::Bool(true));
        let mut previous: Option<image::RgbaImage> = None;
        for i in 0..80 {
            e.evaluate(g.graph(), i as f32 / 25.0, &[n]).unwrap();
            assert_eq!(e.error(n), None);
            let img = e.read_rgba8(n).unwrap();
            assert!(img.pixels().any(|p| p.0[3] == 255), "empty image at instant {i}");
            if let Some(p) = &previous {
                assert!(*p != img, "the image does not advance at instant {i}");
            }
            previous = Some(img);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// UHD frame rates of the node (not run by default): generates 8-bit H.264, 10-bit HEVC and ProRes
    /// 422 in 4K at 24 / 25 / 30 / 60 fps and measures the frames per second the node sustains
    /// (1920x1080 output, synced mode, looping). `PROJEKT_VIDEO_UHD=report_path` also writes
    /// the table to that file.
    /// `cargo test -p projekt-engine --features video --release uhd_benchmark -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn uhd_benchmark() {
        let Some(mut e) = engine() else { return };
        e.set_offline(true);
        let d = folder("uhd");
        let formats: [(&str, &[&str], &str); 3] =
            [("h264", H264_8, "mp4"), ("hevc10", HEVC_10, "mp4"), ("prores422", PRORES_422, "mov")];
        let mut report = String::new();
        for (name, encoding, ext) in formats {
            for fps in [24u32, 25, 30, 60] {
                let seconds = if name == "prores422" { 1.0 } else { 2.0 };
                let Some(video) = encoded_pattern(&d, &format!("{name}-{fps}.{ext}"), "3840x2160", fps, seconds, encoding) else {
                    println!("MEASURE {name} {fps}: encoder missing");
                    break;
                };
                for (acceleration, accel) in [(0, "auto"), (4, "software")] {
                    let mut g = History::new(Graph::new());
                    let n = video_node(&mut g, &video, acceleration, true, 1920, 1080);
                    param(&mut g, n, "loop", ParamValue::Bool(true));
                    param(&mut g, n, "tex_format", ParamValue::Int(0));
                    let t0 = std::time::Instant::now();
                    e.evaluate(g.graph(), 0.0, &[n]).unwrap();
                    let open_time = t0.elapsed();
                    assert_eq!(e.error(n), None, "{name} {fps} {accel}");
                    let frames = 240;
                    let start = std::time::Instant::now();
                    for i in 1..=frames {
                        e.evaluate(g.graph(), i as f32 / fps as f32, &[n]).unwrap();
                    }
                    let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
                    let duration = start.elapsed().as_secs_f64();
                    let row = format!(
                        "| {name} 4K {fps} i/s | {accel} | {:.0} i/s | {:.0} ms | {} |\n",
                        frames as f64 / duration,
                        open_time.as_secs_f64() * 1000.0,
                        e.info(n).unwrap_or("").lines().next().unwrap_or("")
                    );
                    print!("MEASURE {row}");
                    report.push_str(&row);
                }
            }
        }
        if let Ok(path) = std::env::var("PROJEKT_VIDEO_UHD") {
            let _ = std::fs::write(path, report);
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// Evaluates the node at instant `t` until it shows the wanted frame, as a snapshot does.
    fn settle(e: &mut crate::Engine, g: &History, n: NodeId, t: f32) -> image::RgbaImage {
        let start = Instant::now();
        loop {
            let img = image_at(e, g, n, t);
            if e.awaiting_data().is_empty() {
                return img;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "no frame at t = {t}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Live, an evaluation never waits for the decoder, even in synced mode: it keeps the frame
    /// shown and says it is not ready, then shows the exact frame once decoded.
    #[test]
    fn live_evaluation_does_not_wait_for_the_decoder() {
        let Some(mut live) = engine() else { return };
        let mut offline = engine().unwrap();
        offline.set_offline(true);
        let d = folder("live");
        let Some(video) = test_pattern(&d, "live.mp4", "320x180", 25, 8) else {
            eprintln!("test skipped: ffmpeg not found");
            return;
        };
        let mut g = History::new(Graph::new());
        let n = video_node(&mut g, &video, 4, true, 320, 180);

        // Opening: the file is not even open when the first evaluation returns.
        live.evaluate(g.graph(), 0.02, &[n]).unwrap();
        assert_eq!(live.awaiting_data(), vec![n], "the opening was waited for");
        let first = settle(&mut live, &g, n, 0.02);
        assert!(first == image_at(&mut offline, &g, n, 0.02));

        // A jump needs a seek: the frame shown stays, nothing is waited for.
        let img = image_at(&mut live, &g, n, 6.02);
        assert_eq!(live.awaiting_data(), vec![n], "the seek was waited for");
        assert!(img == first, "the previous frame must stay during a seek");
        let reference = image_at(&mut offline, &g, n, 6.02);
        assert!(reference != first);
        assert!(settle(&mut live, &g, n, 6.02) == reference);

        // Backwards, the same.
        let img = image_at(&mut live, &g, n, 3.02);
        assert_eq!(live.awaiting_data(), vec![n], "the seek backwards was waited for");
        assert!(img == reference);
        assert!(settle(&mut live, &g, n, 3.02) == image_at(&mut offline, &g, n, 3.02));
        let _ = std::fs::remove_dir_all(d);
    }

    /// Cost of the video nodes of a real project in live playback (not run by default). The
    /// transport plays in real time at 60 evaluations per second, and the time of each
    /// evaluation of each `texture.video` node is reported, the opening apart.
    /// `PROJEKT_VIDEO_CLIP=file.projekt PROJEKT_VIDEO_BEATS=128:40,480:24 [PROJEKT_VIDEO_BPM=183]
    /// cargo test -p projekt-engine --features video --release live_playback_benchmark --
    /// --ignored --nocapture` (`PROJEKT_VIDEO_BEATS`: start beat and length of each passage).
    #[test]
    #[ignore]
    fn live_playback_benchmark() {
        let Ok(project) = std::env::var("PROJEKT_VIDEO_CLIP") else { return };
        let Some(mut e) = engine() else { return };
        let project = PathBuf::from(project);
        let graph = Graph::from_json(&std::fs::read_to_string(&project).unwrap()).unwrap();
        e.set_project_folder(project.parent());
        let bpm: f32 = std::env::var("PROJEKT_VIDEO_BPM").ok().and_then(|v| v.parse().ok()).unwrap_or(183.0);
        let passages = std::env::var("PROJEKT_VIDEO_BEATS").unwrap_or_else(|_| "128:40,480:24".into());
        let videos: Vec<NodeId> = graph.nodes().filter(|n| n.kind == "texture.video").map(|n| n.id).collect();
        for passage in passages.split(',') {
            let (first, length) = passage.split_once(':').expect("start:length");
            let (first, length): (f32, f32) = (first.parse().unwrap(), length.parse().unwrap());
            let frames = (length * 60.0 / bpm * 60.0) as u32;
            let t0 = Instant::now();
            let at = |e: &mut crate::Engine, beats: f32, time: f32| {
                let message = msg_transport(true, bpm, beats, 4, 4);
                e.set_ableton(Some(simulated_ableton(t0, &[(Duration::ZERO, message)], Duration::ZERO)));
                e.evaluate(&graph, time, &videos).unwrap();
            };
            // Opening and first frame, not measured: the transport waits at the start.
            let opening = Instant::now();
            at(&mut e, first, 0.0);
            while !e.awaiting_data().is_empty() && opening.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(5));
                at(&mut e, first, 0.0);
            }
            println!("passage {passage}: opened in {:.0} ms", opening.elapsed().as_secs_f64() * 1000.0);
            let mut times = vec![Vec::new(); videos.len()];
            let mut late = vec![0u32; videos.len()];
            let start = Instant::now();
            for k in 1..=frames {
                let due = start + Duration::from_secs_f64(f64::from(k) / 60.0);
                std::thread::sleep(due.saturating_duration_since(Instant::now()));
                let seconds = k as f32 / 60.0;
                at(&mut e, first + seconds * bpm / 60.0, seconds);
                let waiting = e.awaiting_data();
                for (i, n) in videos.iter().enumerate() {
                    times[i].push(e.compute_time(*n).unwrap_or_default().as_secs_f64() * 1000.0);
                    late[i] += u32::from(waiting.contains(n));
                }
                let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
            }
            for (i, n) in videos.iter().enumerate() {
                assert_eq!(e.error(*n), None);
                let name = &graph.node(*n).unwrap().name;
                let mut sorted = times[i].clone();
                sorted.sort_by(f64::total_cmp);
                let q = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];
                println!(
                    "MEASURE {passage} {name}: avg {:.2} ms, p99 {:.2} ms, max {:.2} ms, over 5 ms {}, late {} / {frames}",
                    sorted.iter().sum::<f64>() / sorted.len() as f64,
                    q(0.99),
                    q(1.0),
                    sorted.iter().filter(|t| **t > 5.0).count(),
                    late[i],
                );
            }
        }
    }

    /// Frame rate measurement (not run by default):
    /// `PROJEKT_VIDEO_MEASURE=file.mp4 cargo test -p projekt-engine --features video --release
    /// frame_rate_benchmark -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn frame_rate_benchmark() {
        let Some(mut e) = engine() else { return };
        e.set_offline(true);
        let Ok(files) = std::env::var("PROJEKT_VIDEO_MEASURE") else { return };
        for file in files.split(',') {
            for (acceleration, name) in [(0, "auto"), (4, "software")] {
                let mut g = History::new(Graph::new());
                let n = video_node(&mut g, Path::new(file), acceleration, true, 1920, 1080);
                param(&mut g, n, "tex_format", ParamValue::Int(0));
                // Opening included in the first evaluation (synced: the frame is awaited).
                let t0 = std::time::Instant::now();
                e.evaluate(g.graph(), 0.0, &[n]).unwrap();
                let open_time = t0.elapsed();
                assert_eq!(e.error(n), None);
                let frames = 300;
                let start = std::time::Instant::now();
                for i in 1..=frames {
                    e.evaluate(g.graph(), i as f32 / 60.0, &[n]).unwrap();
                }
                let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
                let duration = start.elapsed().as_secs_f64();
                println!(
                    "MEASURE {file} {name}: {:.0} fps ({frames} frames in {duration:.2} s, open {:.0} ms) | {}",
                    frames as f64 / duration,
                    open_time.as_secs_f64() * 1000.0,
                    e.info(n).unwrap_or("")
                );
            }
        }
    }
}
