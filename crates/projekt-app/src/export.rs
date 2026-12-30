//! Deterministic offline export (`projekt --export`, File menu "Exporter la vidéo…"): the
//! project is rendered frame by frame on its own clock, not in real time, in a windowless engine
//! (see docs/export-video.md).
//!
//! - Frame `k` is evaluated at project time `start + k / fps`, with the engine in offline mode
//!   ([`Engine::set_offline`]): the `audio.player` nodes advance with the project time and play
//!   no sound, so their analysis channels (bands, attacks, beats) are computed for the very
//!   instant of the frame. Two exports of the same project give the same frames.
//! - Every `audio.player` runs from the first frame, at the position the export starts from.
//!   The sound of the first one is rendered from its file over the same interval (position,
//!   speed, volume, loop) and muxed into the file.
//! - `--position` starts on a simulated Ableton transport, playing from that position (quarter
//!   notes) at `--bpm`, else at the tempo of the scene, else 120: the `ableton.*` nodes follow it
//!   frame by frame. `--link-slot` simulates Projekt Link FX slots (see [`crate::simulation`]).
//! - `--warmup` evaluates the frames before the start, without writing them, to replay the
//!   state of particles, feedback or smoothing.
//! - The output texture is read back with one frame of overlap (the copy of frame `k` is in
//!   flight while frame `k - 1` is converted) and encoded on the recorder thread.
//! - The output is written beside its destination and put in place once complete
//!   ([`StagedOutput`]): a cancelled or failed export changes no existing file.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use projekt_engine::{Engine, files::resolve_path, new_headless};
use projekt_graph::{Graph, NodeId, ParamValue, TextureFormat};
use projekt_i18n::t;
use projekt_link::TransportSnapshot;
use projekt_mcp::{MAX_WARMUP, SimulationOptions};
use projekt_video::export::{AUDIO_RATE, Codec, EncodeSettings, Recorder, StagedOutput};

use crate::simulation::{self, DEFAULT_BPM, LinkSimulation};

/// Maximum wait for the media of the project (video first frame, audio file) to be loaded.
const LOAD_TIMEOUT: Duration = Duration::from_secs(30);

/// What to export.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportJob {
    pub output: PathBuf,
    /// Duration in seconds.
    pub duration: f64,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    /// Project time of the first frame (seconds). Absent: 0, or the time of `position`.
    pub start: Option<f64>,
    /// Simulated Ableton transport, playing from this position (quarter notes).
    pub position: Option<f64>,
    pub codec: Codec,
    /// True when the user accepted that existing files are replaced (always on the command line).
    /// See [`StagedOutput::create`].
    pub replace: bool,
    /// Video bit rate in Mbit/s (0: automatic).
    pub bitrate: f32,
    /// Tempo, simulated Projekt Link slots and warmup (absent: no warmup).
    pub simulation: SimulationOptions,
}

impl ExportJob {
    /// Project time of the first frame, with a simulated transport at `bpm`.
    pub fn first_time(&self, bpm: f64) -> f64 {
        self.start.unwrap_or_else(|| self.position.map_or(0.0, |p| p * 60.0 / bpm))
    }

    /// Number of frames: `duration * fps`, rounded.
    pub fn frames(&self) -> u64 {
        (self.duration * f64::from(self.fps)).round().max(1.0) as u64
    }
}

/// Result of an export.
#[derive(Clone, Debug, Default)]
pub struct ExportReport {
    /// Where the output is: a PNG sequence may have gone to a new folder.
    pub path: PathBuf,
    pub encoder: String,
    pub frames: u64,
    pub width: u32,
    pub height: u32,
    /// Name of the `audio.player` whose sound is in the file.
    pub audio: Option<String>,
    /// Fingerprint of every rendered frame (RGBA8), to compare two exports.
    pub hashes: Vec<u64>,
    pub warnings: Vec<String>,
}

/// Progress of an export: frames done out of the total.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    pub frame: u64,
    pub total: u64,
}

/// Sound of an `audio.player`, rendered offline.
struct PlayerSound {
    track: projekt_audio::Track,
    /// Position of the first sample, in frames of the track.
    position: f64,
    speed: f64,
    gain: f32,
    looping: bool,
}

impl PlayerSound {
    /// Interleaved stereo samples at [`AUDIO_RATE`] from sample `from` (counted from the start
    /// of the export) for `count` samples.
    fn render(&self, from: u64, count: usize) -> Vec<f32> {
        let frames = self.track.frames.len();
        let step = self.speed * f64::from(self.track.sample_rate) / f64::from(AUDIO_RATE);
        let mut out = Vec::with_capacity(count * 2);
        for s in 0..count as u64 {
            let mut pos = self.position + (from + s) as f64 * step;
            if frames == 0 {
                out.extend_from_slice(&[0.0, 0.0]);
                continue;
            }
            if pos >= frames as f64 {
                if self.looping {
                    pos %= frames as f64;
                } else {
                    out.extend_from_slice(&[0.0, 0.0]);
                    continue;
                }
            }
            let i = (pos as usize).min(frames - 1);
            let next = if i + 1 < frames { i + 1 } else if self.looping { 0 } else { i };
            let f = (pos - i as f64) as f32;
            let (a, b) = (self.track.frames[i], self.track.frames[next]);
            out.push((a[0] + (b[0] - a[0]) * f) * self.gain);
            out.push((a[1] + (b[1] - a[1]) * f) * self.gain);
        }
        out
    }
}

fn float(graph: &Graph, node: NodeId, name: &str, default: f32) -> f32 {
    match graph.node(node).and_then(|n| n.params.get(name)) {
        Some(ParamValue::Float(v)) => *v,
        Some(ParamValue::Int(v)) => *v as f32,
        _ => default,
    }
}

fn boolean(graph: &Graph, node: NodeId, name: &str, default: bool) -> bool {
    match graph.node(node).and_then(|n| n.params.get(name)) {
        Some(ParamValue::Bool(v)) => *v,
        _ => default,
    }
}

fn text(graph: &Graph, node: NodeId, name: &str) -> String {
    match graph.node(node).and_then(|n| n.params.get(name)) {
        Some(ParamValue::Text(v)) => v.clone(),
        _ => String::new(),
    }
}

/// RGBA8 value of each 16-bit float (clamped to [0, 1], like `Engine::read_rgba8`).
fn f16_table() -> Vec<u8> {
    (0..=u16::MAX)
        .map(|h| {
            let f = projekt_engine_f16(h);
            if f.is_nan() { 0 } else { (f.clamp(0.0, 1.0) * 255.0).round() as u8 }
        })
        .collect()
}

fn projekt_engine_f16(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let mant = f32::from(h & 0x3ff);
    match exp {
        0 => sign * mant * 2f32.powi(-24),
        31 => if mant == 0.0 { sign * f32::INFINITY } else { f32::NAN },
        e => sign * (1.0 + mant / 1024.0) * 2f32.powi(e - 15),
    }
}

/// Readback of the output texture with one frame of overlap.
struct Reader {
    buffers: [wgpu::Buffer; 2],
    stride: u32,
    pixel: u32,
    width: u32,
    height: u32,
    format: TextureFormat,
    table: Vec<u8>,
    /// Buffer index and frame number of the copy in flight.
    in_flight: Option<(usize, u64)>,
}

impl Reader {
    fn new(device: &wgpu::Device, width: u32, height: u32, format: TextureFormat) -> Self {
        let pixel = match format {
            TextureFormat::Rgba16Float => 8,
            TextureFormat::Rgba8 => 4,
        };
        let stride = (width * pixel).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("projekt.export.readback"),
                size: u64::from(stride) * u64::from(height),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        };
        Self {
            buffers: [buffer(), buffer()],
            stride,
            pixel,
            width,
            height,
            format,
            table: if format == TextureFormat::Rgba16Float { f16_table() } else { Vec::new() },
            in_flight: None,
        }
    }

    /// Copies `texture` into the free buffer and requests its mapping.
    fn copy(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, texture: &wgpu::Texture, frame: u64) {
        let index = self.in_flight.map_or(0, |(i, _)| 1 - i);
        let mut enc = device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &self.buffers[index],
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.stride), rows_per_image: Some(self.height) },
            },
            wgpu::Extent3d { width: self.width, height: self.height, depth_or_array_layers: 1 },
        );
        queue.submit(Some(enc.finish()));
        self.buffers[index].slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.in_flight = Some((index, frame));
    }

    /// Waits for the copy in flight and returns its RGBA8 pixels (even size: `out_w` x `out_h`).
    fn finish(&mut self, device: &wgpu::Device, out_w: u32, out_h: u32) -> Result<Option<(u64, Vec<u8>)>, String> {
        let Some((index, frame)) = self.in_flight.take() else { return Ok(None) };
        device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        let buffer = &self.buffers[index];
        let data = buffer.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        let mut out = Vec::with_capacity((out_w * out_h * 4) as usize);
        for y in 0..out_h as usize {
            let row = &data[y * self.stride as usize..][..(out_w * self.pixel) as usize];
            match self.format {
                TextureFormat::Rgba8 => out.extend_from_slice(row),
                TextureFormat::Rgba16Float => {
                    out.extend(row.as_chunks::<2>().0.iter().map(|c| self.table[usize::from(u16::from_le_bytes([c[0], c[1]]))]))
                }
            }
        }
        drop(data);
        buffer.unmap();
        Ok(Some((frame, out)))
    }
}

/// Deterministic fingerprint of a frame (FNV-1a 64).
fn fingerprint(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Exports `graph` (relative paths from `folder`) as described by `job`. `progress` is called
/// after each frame; `cancel` set to true stops the export (what it wrote is deleted).
pub fn run(
    graph: &Graph,
    folder: Option<&Path>,
    job: &ExportJob,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<ExportReport, String> {
    if !(job.duration.is_finite() && job.duration > 0.0) {
        return Err(t!("export.error.duration"));
    }
    let output = graph.nodes().find(|n| n.kind == "output.screen").ok_or_else(|| t!("export.error.no_output"))?.id;
    // Before any rendering: a refused destination is told at once.
    let staged = StagedOutput::create(&job.output, job.codec, job.replace).map_err(|e| e.to_string())?;
    let players = simulation::players(graph);
    let player = players.first().and_then(|id| graph.node(*id)).map(|n| (n.id, n.name.clone()));
    let bpm = job.simulation.bpm.or_else(|| simulation::scene_tempo(graph)).unwrap_or(DEFAULT_BPM);
    let link = LinkSimulation::load(&job.simulation.link_slots, folder)?;
    let simulated = job.position.is_some() || job.simulation.bpm.is_some() || !job.simulation.link_slots.is_empty();
    let h = new_headless().map_err(|e| e.to_string())?;
    let mut engine = Engine::new(h.device, h.queue);
    engine.set_resolution(job.width.max(2), job.height.max(2));
    engine.set_project_folder(folder);
    engine.set_offline(true);
    let origin = engine.offline_origin();
    let fps = f64::from(job.fps.max(1));
    let t0 = job.first_time(bpm);
    let warmup = (job.simulation.warmup.unwrap_or(0.0).clamp(0.0, MAX_WARMUP) * fps).round() as u64;
    let first = t0 - warmup as f64 / fps;
    // Playing transport of frame time `t`, dated on the engine's offline clock.
    let ableton = |t: f64| {
        simulated.then(|| {
            let beats = job.position.unwrap_or(t0 * bpm / 60.0) + (t - t0) * bpm / 60.0;
            let at = origin + Duration::from_secs_f64(t.max(0.0));
            let transport = TransportSnapshot { playing: true, bpm: bpm as f32, beats, num: 4, den: 4, received_at: Some(at) };
            link.snapshot(transport, beats * 60.0 / bpm, at)
        })
    };
    let mut targets = vec![output];
    targets.extend(&players);
    let mut warnings = Vec::new();

    // Loading: video first frames and the audio files, at the first instant (time does not move,
    // so the players do not advance).
    let started = Instant::now();
    loop {
        engine.set_ableton(ableton(first));
        engine.evaluate(graph, first as f32, &targets).map_err(|e| e.to_string())?;
        let mut waiting: Vec<NodeId> = engine.awaiting_data();
        waiting.extend(
            players.iter().filter(|&&p| engine.error(p).is_none() && simulation::player_duration(&engine, p).is_none()),
        );
        if waiting.is_empty() {
            break;
        }
        if started.elapsed() > LOAD_TIMEOUT || cancel.load(Ordering::Relaxed) {
            for id in waiting {
                if let Some(n) = graph.node(id) {
                    warnings.push(t!("export.warning.waiting", name = n.name));
                }
            }
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    // The players start where the export starts; the sound is the one of the first.
    simulation::seek_players(&mut engine, graph, &players, job.position, t0, first.max(0.0));
    let mut sound = None;
    if let Some((p, name)) = &player
        && engine.error(*p).is_none()
        && boolean(graph, *p, "playing", true)
    {
        let path = resolve_path(&text(graph, *p, "file"), folder);
        match projekt_audio::decode_file(&path) {
            Ok(track) => {
                let muted = boolean(graph, *p, "muted", false);
                let seconds = simulation::player_position(graph, *p, job.position, t0, t0, track.duration());
                let position = seconds * f64::from(track.sample_rate);
                sound = Some((
                    name.clone(),
                    PlayerSound {
                        position,
                        speed: f64::from(float(graph, *p, "speed", 1.0).max(0.0)),
                        gain: if muted { 0.0 } else { float(graph, *p, "volume", 1.0).clamp(0.0, 4.0) },
                        looping: boolean(graph, *p, "loop", false),
                        track,
                    },
                ));
            }
            Err(e) => warnings.push(t!("export.error.audio_file", name = name, error = e)),
        }
    }

    let (tw, th) = engine.size(output).unwrap_or((job.width, job.height));
    let format = engine.format(output).unwrap_or(TextureFormat::Rgba16Float);
    let (w, h) = (tw & !1, th & !1);
    // Warmup: the frames before the start are evaluated and not written.
    for k in 0..warmup {
        if cancel.load(Ordering::Relaxed) {
            return Err(t!("export.error.cancelled"));
        }
        let t = first + k as f64 / fps;
        engine.set_ableton(ableton(t));
        evaluate_frame(&mut engine, graph, t, &targets)?;
    }

    let recorder = Recorder::start(EncodeSettings {
        path: staged.path().to_path_buf(),
        codec: job.codec,
        width: w.max(2),
        height: h.max(2),
        fps: job.fps.max(1),
        bitrate_mbps: job.bitrate,
        audio: sound.is_some(),
        fragmented: false,
    });
    let mut reader = Reader::new(engine.device(), tw, th, format);
    let total = job.frames();
    let mut hashes = Vec::with_capacity(total as usize);
    let mut audio_done: u64 = 0;
    // The file is closed before `staged` removes it.
    let fail = |recorder: Recorder, e: String| -> String {
        let _ = recorder.finish();
        e
    };
    for k in 0..total {
        if cancel.load(Ordering::Relaxed) {
            return Err(fail(recorder, t!("export.error.cancelled")));
        }
        let t = t0 + k as f64 / fps;
        engine.set_ableton(ableton(t));
        if let Err(e) = evaluate_frame(&mut engine, graph, t, &targets) {
            return Err(fail(recorder, e));
        }
        let Some(texture) = engine.texture(output) else {
            return Err(fail(recorder, t!("export.error.no_output")));
        };
        let texture = texture.clone();
        let previous = match reader.finish(engine.device(), w, h) {
            Ok(p) => p,
            Err(e) => return Err(fail(recorder, e)),
        };
        reader.copy(engine.device(), engine.queue(), &texture, k);
        if let Some((frame, data)) = previous {
            hashes.push(fingerprint(&data));
            if let Err(e) = recorder.video(data, frame as i64) {
                return Err(fail(recorder, e));
            }
        }
        // The sound of the interval [t, t + 1 / fps).
        if let Some((_, s)) = &sound {
            let end = ((k + 1) as f64 * f64::from(AUDIO_RATE) / fps).round() as u64;
            recorder.audio(s.render(audio_done, (end - audio_done) as usize));
            audio_done = end;
        }
        progress(Progress { frame: k + 1, total });
    }
    match reader.finish(engine.device(), w, h) {
        Ok(Some((frame, data))) => {
            hashes.push(fingerprint(&data));
            if let Err(e) = recorder.video(data, frame as i64) {
                return Err(fail(recorder, e));
            }
        }
        Ok(None) => {}
        Err(e) => return Err(fail(recorder, e)),
    }
    for n in graph.nodes() {
        if let Some(e) = engine.error(n.id) {
            warnings.push(t!("export.warning.node_error", name = n.name, error = e));
        }
    }
    let status = recorder.finish();
    if let Some(e) = status.error {
        return Err(e);
    }
    let published = staged.publish().map_err(|e| e.to_string())?;
    if published.leftovers > 0 {
        warnings.push(t!("export.warning.leftovers", path = published.path.display(), count = published.leftovers));
    }
    Ok(ExportReport {
        path: published.path,
        encoder: status.encoder.unwrap_or_default(),
        frames: status.frames,
        width: w,
        height: h,
        audio: sound.map(|(n, _)| n),
        hashes,
        warnings,
    })
}

/// Evaluates the frame of project time `t`. A video in locked mode seeks for each frame: it is
/// waited for (bounded).
fn evaluate_frame(engine: &mut Engine, graph: &Graph, t: f64, targets: &[NodeId]) -> Result<(), String> {
    engine.evaluate(graph, t as f32, targets).map_err(|e| e.to_string())?;
    let wait = Instant::now();
    while !engine.awaiting_data().is_empty() && wait.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(2));
        let _ = engine.evaluate(graph, t as f32, targets);
    }
    Ok(())
}

/// Command line arguments of `--export` (after `--export`).
pub fn parse(args: &[&str]) -> Result<(PathBuf, ExportJob), String> {
    let (Some(project), Some(output)) = (args.first(), args.get(1)) else {
        return Err(t!("export.cli.usage"));
    };
    if project.starts_with('-') || output.starts_with('-') {
        return Err(t!("export.cli.usage"));
    }
    let (mut duration, mut fps, mut size, mut start, mut position, mut codec, mut bitrate) = (None, None, None, None, None, None, 0.0f32);
    let mut simulation = SimulationOptions::default();
    let mut it = args[2..].iter();
    while let Some(option) = it.next() {
        let value = it.next().ok_or_else(|| t!("export.cli.error.missing", option = option))?;
        let bad = || t!("export.cli.error.value", option = option, value = value);
        let number = || value.parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.0).ok_or_else(bad);
        match *option {
            "--duration" => {
                let d = number()?;
                if d <= 0.0 {
                    return Err(bad());
                }
                duration = Some(d);
            }
            "--fps" => fps = Some(value.parse::<u32>().ok().filter(|f| (1..=240).contains(f)).ok_or_else(bad)?),
            "--size" => {
                let (w, h) = value.split_once(['x', 'X']).ok_or_else(bad)?;
                let (w, h) = (w.parse::<u32>().map_err(|_| bad())?, h.parse::<u32>().map_err(|_| bad())?);
                if !(2..=8192).contains(&w) || !(2..=8192).contains(&h) {
                    return Err(bad());
                }
                size = Some((w, h));
            }
            "--start" => start = Some(number()?),
            "--position" => position = Some(number()?),
            "--codec" => codec = Some(Codec::parse(value).ok_or_else(bad)?),
            "--bitrate" => bitrate = number()? as f32,
            "--bpm" => simulation.bpm = Some(crate::cli::bpm_parsed(Some(value))?),
            "--warmup" => simulation.warmup = Some(crate::cli::warmup_parsed(Some(value))?),
            "--link-slot" => crate::cli::link_slot_parsed(Some(value), &mut simulation.link_slots)?,
            other => return Err(t!("cli.error.unknown_option", option = other)),
        }
    }
    let duration: f64 = duration.ok_or_else(|| t!("export.cli.error.missing", option = "--duration"))?;
    let fps = fps.ok_or_else(|| t!("export.cli.error.missing", option = "--fps"))?;
    let (width, height) = size.ok_or_else(|| t!("export.cli.error.missing", option = "--size"))?;
    let output = PathBuf::from(output);
    let codec = codec.unwrap_or_else(|| Codec::for_path(&output));
    Ok((PathBuf::from(project), ExportJob { output, duration, fps, width, height, start, position, codec, replace: true, bitrate, simulation }))
}

/// `projekt --export`: reads the project, exports it, prints the progress on standard error.
pub fn command(project: &Path, job: &ExportJob) -> Result<(), String> {
    let source = std::fs::read_to_string(project).map_err(|e| t!("cli.error.read", path = project.display(), error = e))?;
    let graph = Graph::from_json(&source).map_err(|e| t!("cli.error.read_project", path = project.display(), error = e))?;
    let started = Instant::now();
    let cancel = AtomicBool::new(false);
    let mut last = Instant::now() - Duration::from_secs(1);
    let report = run(&graph, project.parent(), job, &cancel, &mut |p| {
        if last.elapsed() > Duration::from_millis(250) || p.frame == p.total {
            last = Instant::now();
            let line = t!("export.cli.progress", frame = p.frame, total = p.total, percent = p.frame * 100 / p.total.max(1));
            eprint!("\r{line}");
        }
    })?;
    eprintln!();
    for w in &report.warnings {
        eprintln!("{w}");
    }
    println!(
        "{}",
        t!(
            "export.cli.done",
            path = report.path.display(),
            encoder = report.encoder,
            frames = report.frames,
            width = report.width,
            height = report.height,
            fps = job.fps,
            audio = report.audio.as_ref().map_or_else(|| t!("export.audio.none"), |n| t!("export.audio.player", name = n)),
            seconds = format!("{:.1}", started.elapsed().as_secs_f64())
        )
    );
    Ok(())
}

/// `projekt --codecs`: encoders that open on this machine, per codec.
pub fn codecs() {
    for codec in Codec::ALL {
        let list = projekt_video::export::available_encoders(codec);
        let list = if list.is_empty() { t!("export.cli.codecs_none") } else { list.join(", ") };
        println!("{}", t!("export.cli.codecs_line", codec = codec.name(), list = list));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn export_arguments_are_parsed() {
        let (p, j) = parse(&["p.projekt", "o.mp4", "--duration", "2", "--fps", "30", "--size", "640x360"]).unwrap();
        assert_eq!(p, PathBuf::from("p.projekt"));
        assert_eq!((j.duration, j.fps, j.width, j.height, j.codec, j.start, j.position), (2.0, 30, 640, 360, Codec::Auto, None, None));
        assert_eq!(j.frames(), 60);
        let (_, j) = parse(&["p", "o.webm", "--duration", "1", "--fps", "60", "--size", "3840x2160", "--position", "16", "--codec", "av1"]).unwrap();
        assert_eq!((j.codec, j.position, j.first_time(DEFAULT_BPM)), (Codec::Av1, Some(16.0), 8.0));
        let (_, j) = parse(&["p", "o.mp4", "--duration", "1", "--fps", "30", "--size", "64x36", "--bpm", "183", "--warmup", "2", "--link-slot", "5=a.wav"]).unwrap();
        assert_eq!((j.simulation.bpm, j.simulation.warmup, j.simulation.link_slots.len()), (Some(183.0), Some(2.0), 1));
        assert_eq!(parse(&["p", "frames", "--duration", "1", "--fps", "1", "--size", "2x2"]).unwrap().1.codec, Codec::Png);
        for bad in [
            &["p", "o.mp4", "--fps", "30", "--size", "640x360"][..],
            &["p", "o.mp4", "--duration", "0", "--fps", "30", "--size", "640x360"],
            &["p", "o.mp4", "--duration", "2", "--fps", "0", "--size", "640x360"],
            &["p", "o.mp4", "--duration", "2", "--fps", "30", "--size", "640"],
            &["p", "o.mp4", "--duration", "2", "--fps", "30", "--size", "640x360", "--codec", "divx"],
            &["p", "o.mp4", "--duration", "2", "--fps", "30", "--size", "640x360", "--bogus", "1"],
            &["p"],
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn offline_sound_follows_position_speed_and_loop() {
        let track = projekt_audio::Track { frames: (0..48_000).map(|i| [i as f32 / 48_000.0, 0.0]).collect(), sample_rate: 48_000 };
        let s = PlayerSound { track, position: 24_000.0, speed: 1.0, gain: 1.0, looping: true };
        let a = s.render(0, 4);
        assert!((a[0] - 0.5).abs() < 1e-6 && a[1] == 0.0);
        // Half a second later the loop wraps to the start.
        let b = s.render(24_000, 2);
        assert!(b[0].abs() < 1e-6, "{b:?}");
        let s = PlayerSound { looping: false, ..s };
        assert_eq!(s.render(24_000, 2), vec![0.0; 4]);
    }

    fn ffprobe(path: &Path, stream: &str, entries: &str) -> Option<String> {
        let out = Command::new("ffprobe")
            .args(["-v", "error", "-count_frames", "-select_streams", stream, "-show_entries", entries, "-of", "csv=p=0"])
            .arg(path)
            .output()
            .ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// Short headless export of an example with an audio player: a file that ffprobe reads with
    /// the right duration and frame count, an audio track, and the same frames twice.
    #[test]
    fn offline_export_is_readable_has_sound_and_is_deterministic() {
        if Command::new("ffprobe").arg("-version").output().is_err() {
            eprintln!("test skipped: ffprobe unavailable");
            return;
        }
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let graph = Graph::from_json(&std::fs::read_to_string(root.join("scene-3d-audio.projekt")).unwrap()).unwrap();
        let folder = std::env::temp_dir().join(format!("projekt-export-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut reports = Vec::new();
        for i in 0..2 {
            let job = ExportJob {
                output: folder.join(format!("export-{i}.mp4")),
                duration: 2.0,
                fps: 30,
                width: 640,
                height: 360,
                start: None,
                position: None,
                codec: Codec::Auto,
                replace: false,
                bitrate: 0.0,
                simulation: Default::default(),
            };
            let mut seen = 0;
            let report = match run(&graph, Some(&root), &job, &AtomicBool::new(false), &mut |p| seen = p.frame) {
                Ok(r) => r,
                Err(e) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => {
                    eprintln!("test skipped (PROJEKT_NO_GPU=1): {e}");
                    return;
                }
                Err(e) => panic!("export impossible ({e}); set PROJEKT_NO_GPU=1 to skip this test"),
            };
            assert_eq!(seen, 60);
            assert_eq!(report.frames, 60, "{report:?}");
            assert_eq!((report.width, report.height), (640, 360));
            assert!(report.audio.is_some(), "{:?}", report.warnings);
            let frames = ffprobe(&job.output, "v:0", "stream=nb_read_frames").unwrap();
            assert_eq!(frames, "60");
            let duration: f64 = ffprobe(&job.output, "v:0", "stream=duration").unwrap().parse().unwrap();
            assert!((duration - 2.0).abs() < 0.05, "{duration}");
            assert_eq!(ffprobe(&job.output, "a:0", "stream=codec_type").unwrap(), "audio");
            reports.push(report);
        }
        assert_eq!(reports[0].hashes, reports[1].hashes, "two exports differ");
        // The scene moves: the frames are not all the same.
        assert!(reports[0].hashes.windows(2).any(|w| w[0] != w[1]));
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// With `--position`, every player is at the position of the transport, including the ones
    /// after the first (here two ramps of level, on two players with their own tempo and offset).
    #[test]
    fn offline_export_places_both_players() {
        let folder = std::env::temp_dir().join(format!("projekt-export-players-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // Silent until 1 s, a sine from 1 s to 2 s, silent after.
        crate::simulation::tests::write_stem(&folder.join("a.wav"));
        let json = r#"{"version":2,"next_id":6,"nodes":{
            "1":{"id":1,"kind":"audio.player","name":"A","position":[0.0,0.0],"params":{"file":{"Text":"a.wav"},"tempo":{"Float":120.0},"loop":{"Bool":false}}},
            "2":{"id":2,"kind":"audio.player","name":"B","position":[0.0,0.0],"params":{"file":{"Text":"a.wav"},"tempo":{"Float":120.0},"loop":{"Bool":false},"offset":{"Float":1.0}}},
            "3":{"id":3,"kind":"texture.color","name":"Couleur","position":[0.0,0.0],"params":{"color":{"Color":[0.0,0.0,0.0,1.0]}},
                 "bindings":{"color.r":{"source":1,"channel":"position","scale":0.25,"offset":0.0},
                             "color.g":{"source":2,"channel":"position","scale":0.25,"offset":0.0}}},
            "4":{"id":4,"kind":"output.screen","name":"Sortie","position":[0.0,0.0],"params":{}}},
            "links":[{"from":{"node":3,"port":"output"},"to":{"node":4,"port":"input"}}],"resolution":[64,36]}"#;
        let graph = Graph::from_json(json).unwrap();
        // 2 quarter notes at 120 BPM: A is at 1 s, B at 2 s (its offset).
        for warmup in [None, Some(0.5)] {
            let job = ExportJob {
                output: folder.join("frames"),
                duration: 0.2,
                fps: 10,
                width: 64,
                height: 36,
                start: None,
                position: Some(2.0),
                codec: Codec::Png,
                replace: true,
                bitrate: 0.0,
                simulation: SimulationOptions { warmup, ..Default::default() },
            };
            match run(&graph, Some(&folder), &job, &AtomicBool::new(false), &mut |_| {}) {
                Ok(_) => {}
                Err(e) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => {
                    eprintln!("test skipped (PROJEKT_NO_GPU=1): {e}");
                    return;
                }
                Err(e) => panic!("export impossible ({e}); set PROJEKT_NO_GPU=1 to skip this test"),
            }
            for (frame, seconds) in [("frame_000000.png", 0.0), ("frame_000001.png", 0.1)] {
                let img = image::open(folder.join("frames").join(frame)).unwrap().to_rgba8();
                let [r, g, ..] = img.get_pixel(0, 0).0;
                let expected = |s: f64| (s * 0.25 * 255.0).round() as i32;
                assert!((i32::from(r) - expected(1.0 + seconds)).abs() <= 2, "warmup {warmup:?}, {frame}: player A {r}");
                assert!((i32::from(g) - expected(2.0 + seconds)).abs() <= 2, "warmup {warmup:?}, {frame}: player B {g}");
            }
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn cancelled_export_stops_and_removes_the_file() {
        let graph = Graph::from_json(crate::project::DEMO).unwrap();
        let folder = std::env::temp_dir().join(format!("projekt-export-cancel-{}", std::process::id()));
        let job = ExportJob {
            output: folder.join("cancel.mp4"),
            duration: 10.0,
            fps: 30,
            width: 320,
            height: 180,
            start: None,
            position: Some(4.0),
            codec: Codec::Auto,
            replace: false,
            bitrate: 0.0,
            simulation: Default::default(),
        };
        let cancel = AtomicBool::new(false);
        let r = run(&graph, None, &job, &cancel, &mut |p| {
            if p.frame == 5 {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        match r {
            Err(e) if e == t!("export.error.cancelled") => assert!(!job.output.exists()),
            Err(e) if std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") => eprintln!("test skipped: {e}"),
            other => panic!("{other:?}"),
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Every file of `folder` and its subfolders, with its content.
    fn contents(folder: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
        let mut out = std::collections::BTreeMap::new();
        for entry in std::fs::read_dir(folder).unwrap().map(Result::unwrap) {
            let path = entry.path();
            if path.is_dir() {
                out.insert(path.clone(), Vec::new());
                out.extend(contents(&path));
            } else {
                out.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
        out
    }

    /// Files that predate an export, in a fresh folder: an old take of a PNG sequence and an old
    /// video.
    fn folder_with_old_files(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("projekt-export-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("take")).unwrap();
        for (file, data) in [("take/frame_000000.png", "old 0"), ("take/frame_999999.png", "old 999999"), ("take/audio.wav", "old sound"), ("old.mp4", "old video")] {
            std::fs::write(folder.join(file), data).unwrap();
        }
        folder
    }

    fn small_job(output: PathBuf, codec: Codec) -> ExportJob {
        ExportJob {
            output,
            duration: 1.0,
            fps: 30,
            width: 64,
            height: 36,
            start: None,
            position: None,
            codec,
            replace: true,
            bitrate: 0.0,
            simulation: Default::default(),
        }
    }

    /// True (test skipped) when the export failed for want of a GPU, on a machine that says so.
    fn no_gpu<T>(r: &Result<T, String>) -> bool {
        std::env::var("PROJEKT_NO_GPU").is_ok_and(|v| v == "1") && r.is_err()
    }

    #[test]
    fn a_cancelled_export_leaves_the_old_files_untouched() {
        let graph = Graph::from_json(crate::project::DEMO).unwrap();
        let folder = folder_with_old_files("cancel-old");
        let before = contents(&folder);
        for (output, codec) in [("take", Codec::Png), ("old.mp4", Codec::Auto)] {
            let cancel = AtomicBool::new(false);
            let r = run(&graph, None, &small_job(folder.join(output), codec), &cancel, &mut |p| {
                if p.frame == 5 {
                    cancel.store(true, Ordering::Relaxed);
                }
            });
            if no_gpu(&r) && r.as_ref().err() != Some(&t!("export.error.cancelled")) {
                return;
            }
            assert_eq!(r.err(), Some(t!("export.error.cancelled")));
            assert_eq!(contents(&folder), before, "{output}");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The encoder fails in the middle (its temporary folder disappears).
    #[test]
    fn a_failed_export_leaves_the_old_files_untouched() {
        let graph = Graph::from_json(crate::project::DEMO).unwrap();
        let folder = folder_with_old_files("fail-old");
        let before = contents(&folder);
        let r = run(&graph, None, &small_job(folder.join("take"), Codec::Png), &AtomicBool::new(false), &mut |p| {
            if p.frame == 5 {
                let temporary = std::fs::read_dir(folder.join("take")).unwrap().map(|e| e.unwrap().path()).find(|p| p.is_dir()).unwrap();
                // The recorder may be writing a frame there at this moment.
                let deadline = Instant::now() + Duration::from_secs(10);
                while let Err(e) = std::fs::remove_dir_all(&temporary) {
                    assert!(Instant::now() < deadline, "{} not removed: {e}", temporary.display());
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        });
        if no_gpu(&r) {
            return;
        }
        assert!(r.as_ref().is_err_and(|e| e.contains("frame_")), "{r:?}");
        assert_eq!(contents(&folder), before);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Same result as before for a script: the frames are in the folder asked for. The frames of
    /// the longer old take stay, and the report says so.
    #[test]
    fn an_accepted_replacement_writes_into_the_folder_and_tells_what_remains() {
        let graph = Graph::from_json(crate::project::DEMO).unwrap();
        let folder = folder_with_old_files("replace");
        let mut job = small_job(folder.join("take"), Codec::Png);
        job.duration = 0.1;
        let report = match run(&graph, None, &job, &AtomicBool::new(false), &mut |_| {}) {
            r if no_gpu(&r) => return,
            r => r.unwrap(),
        };
        assert_eq!(report.path, folder.join("take"));
        assert!(report.warnings.contains(&t!("export.warning.leftovers", path = report.path.display(), count = 2)), "{:?}", report.warnings);
        assert!(image::open(folder.join("take/frame_000000.png")).is_ok());
        assert_eq!(std::fs::read(folder.join("take/frame_999999.png")).unwrap(), b"old 999999");
        assert_eq!(std::fs::read_dir(folder.join("take")).unwrap().count(), 5, "3 frames, 2 old files");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
