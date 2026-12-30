//! `output.file`: records its input texture into a video file while the project plays (Movie
//! File Out). See docs/export-video.md.
//!
//! - `recording` true opens `<folder>/<name>-<date>-<time>Z.<ext>` (folder relative to the
//!   project; a name already taken gets `-2`, `-3`...), false closes it: the encoder thread
//!   finalizes the file while the project plays on, and the result (saved, or why not) is shown
//!   once it is known. The codec is tried hardware first (NVENC, QSV, AMF, VAAPI),
//!   then with the free encoders of the ffmpeg build (`projekt_video::export::candidates`).
//! - The render thread never waits: the texture is converted to RGBA8 at the output size and
//!   copied into a ring of buffers, mapped on a later evaluation (one or two frames of latency),
//!   then handed to the encoder thread ([`Recorder::try_video`]).
//! - Timestamps follow the wall clock at the `fps` rate: a frame that the render skipped, that
//!   found every buffer in flight or that the encoder could not take is counted as lost.
//! - `audio` 1 records the sound played by the machine (system output monitor), mono
//!   duplicated on both channels, resampled to 48 kHz.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Instant;

use projekt_video::export::{AUDIO_RATE, Codec, EncodeSettings, Recorder, RecorderStatus, timestamped_name};

use crate::files::resolve_path;
use crate::{Context, FullscreenPipeline, OpResult, Operator, Params, Uniforms, header, operator};

/// Number of readback buffers.
const SLOTS: usize = 4;

const CONVERT: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    return clamp(textureSampleLevel(source, smp, in.uv, 0.0), vec4<f32>(0.0), vec4<f32>(1.0));
}
"#;

const MAP_PENDING: u8 = 0;
const MAP_DONE: u8 = 1;

enum SlotState {
    Free,
    Encoded,
    Mapping(Arc<AtomicU8>),
}

struct Slot {
    buffer: wgpu::Buffer,
    pts: i64,
    state: SlotState,
}

/// File being written and its counters.
struct Session {
    recorder: Recorder,
    size: (u32, u32),
    fps: f64,
    started: Instant,
    /// Timestamp (frames since the start) of the last frame encoded on the GPU.
    last_pts: Option<i64>,
    lost: u64,
    capture: Option<projekt_audio::RawCapture>,
    /// Resampling position of the captured sound (fraction of a source sample).
    phase: f64,
    last_sample: f32,
    /// Why the sound could not be captured (the video is recorded without it).
    audio_warning: Option<String>,
}

/// Recording stopped, whose file is being finalized by its thread.
struct Finalizing {
    recorder: Recorder,
    lost: u64,
}

/// What a finalization came to, once the file is closed.
enum Settled {
    Saved(String),
    Failed(String),
}

impl Finalizing {
    /// Outcome of the file, read without waiting; `None` while it is still being closed.
    fn settled(&self) -> Option<Settled> {
        let status = self.recorder.status();
        if !status.finished {
            return None;
        }
        let path = status.path.as_deref().map_or_else(|| "...".into(), |p| p.display().to_string());
        Some(match status.error {
            None => Settled::Saved(projekt_i18n::t!("node.output.file.info.saved", path = path, frames = status.frames, lost = self.lost)),
            Some(e) => Settled::Failed(projekt_i18n::t!("node.output.file.error.not_saved", path = path, error = e)),
        })
    }
}

#[derive(Default)]
struct FileOutput {
    pipeline: Option<Rc<FullscreenPipeline>>,
    target: Option<(wgpu::Texture, wgpu::TextureView, (u32, u32))>,
    slots: Vec<Slot>,
    session: Option<Session>,
    finalizing: Vec<Finalizing>,
    info: Option<String>,
    /// Why the stopped recordings are not complete, until they are shown: a new recording does not
    /// clear a failure nobody has seen yet.
    failures: Vec<String>,
    /// The failures were given to the engine (see `warning`) since they were last changed.
    failures_shown: Cell<bool>,
}

impl Drop for FileOutput {
    /// The node is deleted, or its project replaced, while it records: the file is closed all the
    /// same, and what it came to stays reported (see `projekt_video::export::take_abandoned_failures`).
    fn drop(&mut self) {
        if let Some(s) = self.session.take() {
            projekt_video::export::abandon(s.recorder);
        }
        for f in self.finalizing.drain(..) {
            projekt_video::export::abandon(f.recorder);
        }
        if !self.failures_shown.get() {
            for e in self.failures.drain(..) {
                projekt_video::export::keep_failure(e);
            }
        }
    }
}

/// Name of the file being written ("..." until it is settled).
fn file_name(status: &RecorderStatus) -> String {
    status.path.as_deref().and_then(Path::file_name).map_or_else(|| "...".into(), |n| n.to_string_lossy().into_owned())
}

/// Linear resampling of mono samples at `rate` to interleaved stereo at [`AUDIO_RATE`].
fn resample(samples: &[f32], rate: u32, phase: &mut f64, last: &mut f32) -> Vec<f32> {
    let step = f64::from(rate.max(1)) / f64::from(AUDIO_RATE);
    let mut out = Vec::with_capacity((samples.len() as f64 / step) as usize * 2 + 2);
    // Position `phase` is relative to `last` (index -1) and `samples` (index 0...).
    let at = |i: isize| if i < 0 { *last } else { samples[i as usize] };
    let mut p = *phase;
    while p + 1.0 < samples.len() as f64 {
        let i = p.floor() as isize;
        let f = (p - p.floor()) as f32;
        let v = at(i) + (at(i + 1) - at(i)) * f;
        out.push(v);
        out.push(v);
        p += step;
    }
    if let Some(l) = samples.last() {
        *last = *l;
        *phase = p - samples.len() as f64;
    }
    out
}

impl FileOutput {
    fn start(&self, ctx: &Context<'_>, input: (u32, u32)) -> Session {
        let codec = Codec::from_index(ctx.params.int("codec"));
        let pick = |p: i32, i: u32| if p > 0 { p as u32 } else { i }.clamp(2, 8192);
        // Encoders want even sizes (4:2:0 chroma).
        let size = (pick(ctx.params.int("width"), input.0) & !1, pick(ctx.params.int("height"), input.1) & !1);
        let fps = f64::from(ctx.params.float("fps")).clamp(1.0, 240.0);
        let folder = resolve_path(&ctx.params.text("folder"), ctx.project_folder);
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let path = folder.join(timestamped_name(&ctx.params.text("name"), codec, unix));
        let capture = (ctx.params.int("audio") == 1).then(|| projekt_audio::RawCapture::open(projekt_audio::SYSTEM_OUTPUT));
        let (capture, audio_error) = match capture {
            Some(Ok(c)) => (Some(c), None),
            Some(Err(e)) => (None, Some(e)),
            None => (None, None),
        };
        let recorder = Recorder::start_live(EncodeSettings {
            path,
            codec,
            width: size.0,
            height: size.1,
            fps: fps.round() as u32,
            bitrate_mbps: ctx.params.float("bitrate").max(0.0),
            audio: capture.is_some(),
            fragmented: true,
        });
        let audio_warning = audio_error.map(|e| projekt_i18n::t!("node.output.file.info.no_audio", error = e));
        Session {
            recorder,
            size,
            fps,
            started: Instant::now(),
            last_pts: None,
            lost: 0,
            capture,
            phase: 0.0,
            last_sample: 0.0,
            audio_warning,
        }
    }

    /// Hands the frames read back since the last evaluation to the encoder.
    fn collect(&mut self, device: &wgpu::Device) {
        let mut waiting = false;
        for slot in &mut self.slots {
            if matches!(slot.state, SlotState::Encoded) {
                let flag = Arc::new(AtomicU8::new(MAP_PENDING));
                let done = flag.clone();
                slot.buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                    done.store(if r.is_ok() { MAP_DONE } else { 2 }, Ordering::Release);
                });
                slot.state = SlotState::Mapping(flag);
            }
            waiting |= matches!(slot.state, SlotState::Mapping(_));
        }
        if !waiting {
            return;
        }
        let _ = device.poll(wgpu::PollType::Poll);
        let mut ready: Vec<(i64, usize)> = Vec::new();
        for (i, slot) in self.slots.iter().enumerate() {
            if let SlotState::Mapping(flag) = &slot.state
                && flag.load(Ordering::Acquire) != MAP_PENDING
            {
                ready.push((slot.pts, i));
            }
        }
        ready.sort();
        for (_, i) in ready {
            let slot = &mut self.slots[i];
            let SlotState::Mapping(flag) = &slot.state else { continue };
            let ok = flag.load(Ordering::Acquire) == MAP_DONE;
            if ok && let Some(s) = self.session.as_mut() {
                let (w, h) = s.size;
                let row = w as usize * 4;
                let stride = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize);
                let data = slot.buffer.slice(..).get_mapped_range().ok().map(|view| {
                    let mut out = Vec::with_capacity(row * h as usize);
                    for y in 0..h as usize {
                        out.extend_from_slice(&view[y * stride..y * stride + row]);
                    }
                    out
                });
                if let Some(data) = data
                    && !s.recorder.try_video(data, slot.pts)
                {
                    s.lost += 1;
                }
            }
            if ok {
                slot.buffer.unmap();
            }
            slot.state = SlotState::Free;
        }
    }

    /// Encodes the conversion of `source` and its copy into a free buffer. False when every
    /// buffer is in flight.
    fn encode(&mut self, ctx: &mut Context<'_>, source: &wgpu::TextureView, size: (u32, u32), pts: i64) -> Result<bool, String> {
        let (w, h) = size;
        let stride = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let index = match self.slots.iter().position(|s| matches!(s.state, SlotState::Free)) {
            Some(i) => i,
            None if self.slots.len() < SLOTS => {
                let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("projekt.output_file.readback"),
                    size: u64::from(stride) * u64::from(h),
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                self.slots.push(Slot { buffer, pts: 0, state: SlotState::Free });
                self.slots.len() - 1
            }
            None => return Ok(false),
        };
        if self.pipeline.is_none() {
            let src = format!("{}{}", header(&["source"]), CONVERT);
            let p = FullscreenPipeline::compile(ctx.device, "output_file_convert", &src, 1, wgpu::TextureFormat::Rgba8Unorm)?;
            self.pipeline = Some(Rc::new(p));
        }
        if self.target.as_ref().is_none_or(|t| t.2 != size) {
            let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.output_file.convert"),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.target = Some((texture, view, size));
        }
        let pipeline = self.pipeline.clone().unwrap();
        let (texture, view, _) = self.target.as_ref().unwrap();
        let view = view.clone();
        ctx.draw(&pipeline, &view, &Uniforms::default(), &[source]);
        let slot = &mut self.slots[index];
        ctx.encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &slot.buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        slot.pts = pts;
        slot.state = SlotState::Encoded;
        Ok(true)
    }

    fn stop(&mut self) {
        if let Some(mut s) = self.session.take() {
            s.recorder.stop();
            self.finalizing.push(Finalizing { recorder: s.recorder, lost: s.lost });
        }
        // Frames in flight belong to the closed file.
        for slot in &mut self.slots {
            if matches!(slot.state, SlotState::Mapping(_)) {
                slot.buffer.unmap();
            }
        }
        self.slots.clear();
    }

    /// Looks, without waiting, at the files being finalized: `info` follows, and a failure is kept
    /// until it is shown.
    fn watch_finalizing(&mut self) {
        let (info, failures, shown) = (&mut self.info, &mut self.failures, &self.failures_shown);
        self.finalizing.retain(|f| match f.settled() {
            None => {
                let status = f.recorder.status();
                *info = Some(projekt_i18n::t!("node.output.file.info.finalizing", path = file_name(&status)));
                true
            }
            Some(Settled::Saved(line)) => {
                *info = Some(line);
                false
            }
            Some(Settled::Failed(e)) => {
                *info = None;
                failures.push(e);
                shown.set(false);
                false
            }
        });
    }

    /// A new recording starts: the outcome of the previous one leaves the info line. A failure
    /// leaves too, but only once it has been shown.
    fn begin_session(&mut self) {
        self.info = None;
        if self.failures_shown.replace(false) {
            self.failures.clear();
        }
    }
}

impl Operator for FileOutput {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.bool("recording") || self.session.is_some() || !self.finalizing.is_empty()
    }

    /// While files are being closed, the state of each one is part of the signature: the node is
    /// evaluated again once a file has settled (its result and its info follow), even while the
    /// project time is paused. Nothing is recomputed while the files are still being written.
    fn external_signature(&self, _params: &Params<'_>, _project_folder: Option<&Path>) -> u64 {
        use std::hash::{Hash, Hasher};
        if self.finalizing.is_empty() {
            return 0;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for f in &self.finalizing {
            f.recorder.status().finished.hash(&mut h);
        }
        h.finish()
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        if !ctx.params.bool("recording") || ctx.offline() {
            self.stop();
            self.watch_finalizing();
            if self.info.is_none() && self.failures.is_empty() {
                self.info = Some(projekt_i18n::t!("node.output.file.info.idle"));
            }
            return Ok(OpResult::Relay("input".into()));
        }
        self.watch_finalizing();
        let Some(input) = ctx.texture("input") else {
            self.collect(ctx.device);
            return Ok(OpResult::Relay("input".into()));
        };
        let (view, input_size) = (input.view.clone(), (input.width, input.height));
        if self.session.is_none() {
            self.slots.clear();
            self.begin_session();
            let session = self.start(ctx, input_size);
            self.session = Some(session);
        }
        self.collect(ctx.device);
        let s = self.session.as_mut().unwrap();
        let status = s.recorder.status();
        let path = file_name(&status);
        if let Some(e) = status.error {
            return Err(projekt_i18n::t!("node.output.file.error.recording", error = e));
        }
        if let Some(c) = s.capture.as_ref() {
            let samples = c.take();
            if !samples.is_empty() {
                let stereo = resample(&samples, c.sample_rate(), &mut s.phase, &mut s.last_sample);
                s.recorder.audio(stereo);
            }
        }
        let pts = (s.started.elapsed().as_secs_f64() * s.fps).floor() as i64;
        let (size, last) = (s.size, s.last_pts);
        if last.is_none_or(|l| pts > l) {
            let skipped = last.map_or(0, |l| (pts - l - 1).max(0) as u64);
            let encoded = self.encode(ctx, &view, size, pts)?;
            let s = self.session.as_mut().unwrap();
            s.lost += skipped + u64::from(!encoded);
            s.last_pts = Some(pts);
        }
        let s = self.session.as_ref().unwrap();
        let elapsed = s.started.elapsed().as_secs();
        let line = projekt_i18n::t!(
            "node.output.file.info.recording",
            path = path,
            encoder = status.encoder.unwrap_or_else(|| "...".into()),
            size = format!("{}x{}", size.0, size.1),
            time = format!("{:02}:{:02}", elapsed / 60, elapsed % 60),
            frames = status.frames,
            lost = s.lost
        );
        self.info = Some(match &s.audio_warning {
            Some(w) => format!("{line} | {w}"),
            None => line,
        });
        Ok(OpResult::Relay("input".into()))
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }

    /// The failures kept, and those of files still being closed. Read without waiting, so that a
    /// file that fails while the project is paused is reported at once.
    fn warning(&self) -> Option<String> {
        let closing = self.finalizing.iter().filter_map(|f| match f.settled() {
            Some(Settled::Failed(e)) => Some(e),
            _ => None,
        });
        let all: Vec<String> = self.failures.iter().cloned().chain(closing).collect();
        if all.is_empty() {
            return None;
        }
        self.failures_shown.set(true);
        Some(all.join(" | "))
    }
}

operator!("output.file", FileOutput);

#[cfg(test)]
mod tests {
    use projekt_video::export::{Codec, EncodeSettings, Recorder};

    use super::{FileOutput, Finalizing, resample};
    use crate::Operator;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn resampling_keeps_the_rate_and_duplicates_channels() {
        let (mut phase, mut last) = (0.0, 0.0);
        let mut total = 0;
        for _ in 0..10 {
            let block = vec![0.25f32; 4410];
            let out = resample(&block, 44_100, &mut phase, &mut last);
            assert!(out.chunks(2).all(|c| c[0] == c[1]));
            total += out.len() / 2;
        }
        // One second at 44.1 kHz gives about one second at 48 kHz.
        assert!((total as i64 - 48_000).abs() < 4, "{total}");
    }

    /// A short live recording writes a file with frames, without blocking the evaluations.
    #[test]
    fn recording_writes_a_png_sequence() {
        let Some(mut e) = engine() else { return };
        let folder = std::env::temp_dir().join(format!("projekt-output-file-{}", std::process::id()));
        let mut g = History::new(Graph::new());
        let color = add_node(&mut g, "texture.color");
        let out = add_node(&mut g, "output.file");
        link(&mut g, color, out, "input");
        param(&mut g, out, "folder", ParamValue::Text(folder.display().to_string()));
        param(&mut g, out, "codec", ParamValue::Int(6));
        param(&mut g, out, "width", ParamValue::Int(64));
        param(&mut g, out, "height", ParamValue::Int(36));
        param(&mut g, out, "fps", ParamValue::Float(30.0));
        param(&mut g, out, "recording", ParamValue::Bool(true));
        let start = std::time::Instant::now();
        let mut t = 0.0;
        // Half a second of wall clock, and at least 15 evaluations: on a loaded machine (other
        // tests in parallel) one evaluation can outlast several frame periods, and a loop bound
        // by the clock alone then hands only one or two frames to the recorder.
        let mut evaluations = 0;
        while start.elapsed().as_secs_f32() < 0.5 || evaluations < 15 {
            evaluations += 1;
            e.evaluate(g.graph(), t, &[out]).unwrap();
            assert!(e.error(out).is_none(), "{:?}", e.error(out));
            // The application's frame loop waits for the GPU at each present: so does the test,
            // so that a GPU shared with other tests does not leave every readback buffer in flight.
            let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
            t += 0.01;
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        param(&mut g, out, "recording", ParamValue::Bool(false));
        // The project time stands still: the end of the file is seen all the same.
        let info = finalized(|| {
            e.evaluate(g.graph(), t, &[out]).unwrap();
            e.info(out).unwrap_or_default().to_string()
        });
        assert!(info.contains("images"), "{info}");
        // Announced once closed: every frame is there already.
        let take = std::fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
        let frames = std::fs::read_dir(take).unwrap().count();
        assert!(frames >= 5, "{frames} frames written ({info})");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Calls `info` until it no longer announces a finalization (20 s at most).
    fn finalized(mut info: impl FnMut() -> String) -> String {
        let start = std::time::Instant::now();
        let prefix = projekt_i18n::t!("node.output.file.info.finalizing", path = "|");
        let prefix = prefix.split('|').next().unwrap();
        loop {
            let line = info();
            if !line.starts_with(prefix) {
                return line;
            }
            assert!(start.elapsed().as_secs() < 20, "still finalizing: {line}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// The result is announced after the finalization, and an error met there is shown.
    #[test]
    fn the_result_waits_for_the_end_of_the_file() {
        let folder = std::env::temp_dir().join(format!("projekt-output-file-end-{}", std::process::id()));
        for fails in [false, true] {
            let mut node = FileOutput::default();
            let recorder = Recorder::start_live(EncodeSettings {
                path: folder.join("take"),
                codec: Codec::Png,
                width: 2,
                height: 1,
                fps: 30,
                bitrate_mbps: 0.0,
                audio: true,
                fragmented: true,
            });
            recorder.video(vec![0; 8], 0).unwrap();
            while recorder.status().frames == 0 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            let path = recorder.status().path.unwrap();
            if fails {
                // `audio.wav` is written at the end: a folder of that name makes it fail.
                std::fs::create_dir(path.join("audio.wav")).unwrap();
            }
            node.finalizing.push(Finalizing { recorder, lost: 0 });
            // Not told to close yet: nothing is announced.
            node.watch_finalizing();
            assert_eq!(node.info, Some(projekt_i18n::t!("node.output.file.info.finalizing", path = path.file_name().unwrap().display())));
            node.finalizing[0].recorder.stop();
            finalized(|| {
                node.watch_finalizing();
                node.info.clone().unwrap_or_default()
            });
            let saved = projekt_i18n::t!("node.output.file.info.saved", path = path.display(), frames = 1, lost = 0);
            assert_eq!(node.info, (!fails).then_some(saved));
            assert_eq!(node.failures.iter().any(|e| e.contains("audio.wav")), fails);
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A live take of one frame. With `fails`, a folder stands where `audio.wav` is written at the
    /// end, so that the file cannot be completed.
    fn take(folder: &std::path::Path, fails: bool) -> (Recorder, std::path::PathBuf) {
        let recorder = Recorder::start_live(EncodeSettings {
            path: folder.join("take"),
            codec: Codec::Png,
            width: 2,
            height: 1,
            fps: 30,
            bitrate_mbps: 0.0,
            audio: true,
            fragmented: true,
        });
        recorder.video(vec![0; 8], 0).unwrap();
        while recorder.status().frames == 0 {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let path = recorder.status().path.unwrap();
        if fails {
            std::fs::create_dir(path.join("audio.wav")).unwrap();
        }
        (recorder, path)
    }

    /// A file still being closed does not make the graph wait at each pass.
    #[test]
    fn a_file_being_closed_does_not_hold_the_node_waiting() {
        let folder = std::env::temp_dir().join(format!("projekt-output-file-ready-{}", std::process::id()));
        let (recorder, _) = take(&folder, false);
        let mut node = FileOutput::default();
        node.finalizing.push(Finalizing { recorder, lost: 0 });
        assert!(node.ready(), "a file being closed is not awaited at each pass");
        drop(node);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A failure settled before a new recording starts stays until it has been shown.
    #[test]
    fn a_settled_failure_is_kept_by_a_new_recording_until_shown() {
        let folder = std::env::temp_dir().join(format!("projekt-output-file-kept-{}", std::process::id()));
        let (recorder, _) = take(&folder, true);
        let mut node = FileOutput::default();
        node.finalizing.push(Finalizing { recorder, lost: 0 });
        node.finalizing[0].recorder.stop();
        let start = std::time::Instant::now();
        while node.failures.is_empty() {
            node.watch_finalizing();
            assert!(start.elapsed().as_secs() < 20, "never settled");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        node.begin_session();
        assert_eq!(node.failures.len(), 1, "not shown yet: the new recording keeps it");
        assert!(node.failures[0].contains("audio.wav"), "{:?}", node.failures);
        assert!(node.warning().is_some());
        node.begin_session();
        assert!(node.failures.is_empty(), "shown: the next recording clears it");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The node is deleted while its file is still being closed: its failure is still reported.
    #[test]
    fn a_failure_of_a_deleted_node_is_still_reported() {
        let folder = std::env::temp_dir().join(format!("projekt-output-file-deleted-{}", std::process::id()));
        let (recorder, _) = take(&folder, true);
        let mut node = FileOutput::default();
        node.finalizing.push(Finalizing { recorder, lost: 0 });
        drop(node);
        let start = std::time::Instant::now();
        let mut reported = vec![];
        while !reported.iter().any(|e: &String| e.contains("audio.wav")) {
            reported.extend(projekt_video::export::take_abandoned_failures());
            assert!(start.elapsed().as_secs() < 20, "never reported: {reported:?}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _ = std::fs::remove_dir_all(&folder);
    }
}
