//! Audio file player: transport (play, position, loop, speed) and analysis of the sound of the
//! file, with or without audio output.
//!
//! - With an output (cpal), the audio callback advances the position: it is the clock, so what
//!   is heard and what is measured stay in sync.
//! - Without an output (no sound card, Xvfb, device not found or lost), an internal clock
//!   advances the position with the elapsed time ([`FilePlayer::update`]).
//! - The analysis ([`FilePlayer::analyze`]) feeds the [`Analyzer`] the samples located between
//!   the previous position and the current position: those are the ones that have just been
//!   played, in both cases.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

use crate::analysis::{Analyzer, WINDOW, STEP};
use crate::decoding::{Track, decode_file};
use crate::diagnostic::{self, TARGET, XrunLog};
use crate::service::{Snapshot, is_transient};

/// State shared with the audio callback. Everything is atomic: the callback never waits.
struct State {
    /// Position in frames of the track (`f64` as bits), maintained by the callback.
    position: AtomicU64,
    /// Requested seek (`f64` as bits; `NAN`: none), consumed by the callback.
    seek: AtomicU64,
    playing: AtomicBool,
    looping: AtomicBool,
    speed: AtomicU32,
    volume: AtomicU32,
    muted: AtomicBool,
    /// False as soon as the output stream reports an error.
    output_alive: AtomicBool,
    /// Buffer underruns reported by the output stream (not fatal).
    xruns: AtomicU64,
    xrun_log: Mutex<XrunLog>,
}

impl State {
    fn new() -> Self {
        Self {
            position: AtomicU64::new(0f64.to_bits()),
            seek: AtomicU64::new(f64::NAN.to_bits()),
            playing: AtomicBool::new(false),
            looping: AtomicBool::new(false),
            speed: AtomicU32::new(1f32.to_bits()),
            volume: AtomicU32::new(1f32.to_bits()),
            muted: AtomicBool::new(false),
            output_alive: AtomicBool::new(true),
            xruns: AtomicU64::new(0),
            xrun_log: Mutex::new(XrunLog::new()),
        }
    }

    /// Error reported by the output stream: an xrun (or another transient incident) is counted
    /// and journaled, the stream stays alive; any other error marks it lost.
    fn on_error(&self, e: &cpal::Error) {
        let kind = e.kind();
        if !is_transient(kind) {
            log::error!(target: TARGET, "audio output error, the output is considered lost: kind={kind:?} {e}");
            self.output_alive.store(false, Ordering::Release);
        } else if kind == cpal::ErrorKind::Xrun {
            let total = self.xruns.fetch_add(1, Ordering::Relaxed) + 1;
            let line = self.xrun_log.lock().unwrap_or_else(|p| p.into_inner()).line(Instant::now(), total);
            if let Some(line) = line {
                log::warn!(target: TARGET, "output {line}");
            }
        } else {
            log::info!(target: TARGET, "transient output event, the output stays open: kind={kind:?} {e}");
        }
    }

    fn position(&self) -> f64 {
        let seek = f64::from_bits(self.seek.load(Ordering::Acquire));
        if seek.is_nan() { f64::from_bits(self.position.load(Ordering::Acquire)) } else { seek }
    }

    /// Takes the requested seek, if any, and returns it.
    fn take_seek(&self) -> Option<f64> {
        let s = f64::from_bits(self.seek.swap(f64::NAN.to_bits(), Ordering::AcqRel));
        (!s.is_nan()).then_some(s)
    }

    fn speed(&self) -> f32 {
        f32::from_bits(self.speed.load(Ordering::Relaxed))
    }

    fn gain(&self) -> f32 {
        if self.muted.load(Ordering::Relaxed) { 0.0 } else { f32::from_bits(self.volume.load(Ordering::Relaxed)) }
    }
}

/// Brings `pos` back into the track of `length` frames: wrapped, or `None` if the end is reached.
fn normalize(pos: f64, length: usize, looping: bool) -> Option<f64> {
    let l = length as f64;
    if pos < l {
        Some(pos.max(0.0))
    } else if looping && l > 0.0 {
        Some(pos % l)
    } else {
        None
    }
}

/// Frame linearly interpolated at position `pos` (next one wrapped if `looping`).
fn sample_at(track: &Track, pos: f64, looping: bool) -> [f32; 2] {
    let n = track.frames.len();
    let i = (pos as usize).min(n - 1);
    let next = if i + 1 < n { i + 1 } else if looping { 0 } else { i };
    let f = (pos - i as f64) as f32;
    let (a, b) = (track.frames[i], track.frames[next]);
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
}

/// A loaded audio file, played or not on an output, and analyzed.
pub struct FilePlayer {
    track: Arc<Track>,
    state: Arc<State>,
    stream: Option<cpal::Stream>,
    /// Why the output is not open (`None`: open, or never requested).
    output_error: Option<String>,
    last_update: Option<Instant>,
    /// Duration (s) elapsed at the last update, to let the analysis fall back when paused.
    recent_dt: f64,
    analyzer: Analyzer,
    /// Next frame of the track to feed to the analyzer.
    analysis_pos: usize,
}

impl FilePlayer {
    /// Decodes `path` (mp3, wav, flac or ogg). No output is opened: see [`Self::open_output`].
    pub fn open(path: &Path) -> Result<Self, String> {
        Ok(Self::from_track(decode_file(path)?))
    }

    /// Player on an already decoded track (tests).
    pub fn from_track(track: Track) -> Self {
        let analyzer = Analyzer::new(track.sample_rate);
        Self {
            track: Arc::new(track),
            state: Arc::new(State::new()),
            stream: None,
            output_error: None,
            last_update: None,
            recent_dt: 0.0,
            analyzer,
            analysis_pos: 0,
        }
    }

    /// Duration of the file (seconds).
    pub fn duration(&self) -> f64 {
        self.track.duration()
    }

    pub fn sample_rate(&self) -> u32 {
        self.track.sample_rate
    }

    /// Playback position (seconds), taking a pending seek into account.
    pub fn position(&self) -> f64 {
        self.state.position() / f64::from(self.track.sample_rate)
    }

    /// True while playing (false when paused and once the end is reached without loop).
    pub fn is_playing(&self) -> bool {
        self.state.playing.load(Ordering::Acquire)
    }

    /// Starts playback; from the end of the file, it restarts from the beginning.
    pub fn play(&mut self) {
        if self.state.position() >= self.track.frames.len() as f64 {
            self.state.seek.store(0f64.to_bits(), Ordering::Release);
        }
        self.state.playing.store(true, Ordering::Release);
    }

    pub fn pause(&mut self) {
        self.state.playing.store(false, Ordering::Release);
    }

    /// Seeks to `seconds` (clamped to the file).
    pub fn seek(&mut self, seconds: f64) {
        let frames = (seconds * f64::from(self.track.sample_rate)).clamp(0.0, self.track.frames.len() as f64);
        self.state.seek.store(frames.to_bits(), Ordering::Release);
    }

    pub fn set_loop(&mut self, looping: bool) {
        self.state.looping.store(looping, Ordering::Relaxed);
    }

    /// Playback speed (1 = normal; the pitch follows, without correction).
    pub fn set_speed(&mut self, speed: f32) {
        self.state.speed.store(speed.clamp(0.0, 16.0).to_bits(), Ordering::Relaxed);
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.state.volume.store(volume.clamp(0.0, 4.0).to_bits(), Ordering::Relaxed);
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.state.muted.store(muted, Ordering::Relaxed);
    }

    /// Opens (or reopens) the audio output on `device` (empty: default output). On failure the
    /// player keeps running on its internal clock and the error is kept.
    pub fn open_output(&mut self, device: &str) -> Result<(), String> {
        self.stream = None;
        self.state.output_alive.store(true, Ordering::Release);
        log::info!(target: TARGET, "audio player output selected: device={device:?} (empty: default output)");
        diagnostic::log_inventory();
        match open_stream(device, self.track.clone(), self.state.clone()) {
            Ok(stream) => {
                self.stream = Some(stream);
                self.output_error = None;
                Ok(())
            }
            Err(e) => {
                log::error!(target: TARGET, "cannot open the audio player output {device:?}: {e}");
                self.output_error = Some(e.clone());
                Err(e)
            }
        }
    }

    /// Number of xruns reported by the output stream since the player exists (not fatal).
    pub fn xruns(&self) -> u64 {
        self.state.xruns.load(Ordering::Relaxed)
    }

    /// Closes the output: playback continues on the internal clock, without sound.
    pub fn close_output(&mut self) {
        self.stream = None;
        self.output_error = None;
    }

    /// True if the position is advanced by an audio output (and not by the internal clock).
    pub fn is_output_open(&self) -> bool {
        self.stream.is_some()
    }

    /// Reason why the output is not open, if it was requested and failed.
    pub fn output_error(&self) -> Option<&str> {
        self.output_error.as_deref()
    }

    /// Advances the internal clock by the time elapsed since the last call (no effect on the
    /// position when an audio output holds the clock).
    pub fn update(&mut self, now: Instant) {
        let dt = self.last_update.map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f64());
        self.last_update = Some(now);
        self.advance(dt);
    }

    /// Advances by `dt` real seconds. Without an audio output, this is what moves the position.
    pub fn advance(&mut self, dt: f64) {
        self.recent_dt = dt;
        if self.stream.is_some() && !self.state.output_alive.load(Ordering::Acquire) {
            // Stream lost along the way (device unplugged): switch to the internal clock.
            self.stream = None;
            self.output_error = Some("flux audio interrompu".into());
        }
        if self.stream.is_some() {
            return;
        }
        let e = &self.state;
        let mut pos = e.take_seek().unwrap_or_else(|| f64::from_bits(e.position.load(Ordering::Acquire)));
        if e.playing.load(Ordering::Acquire) {
            pos += dt * f64::from(e.speed()) * f64::from(self.track.sample_rate);
            match normalize(pos, self.track.frames.len(), e.looping.load(Ordering::Relaxed)) {
                Some(p) => pos = p,
                None => {
                    pos = self.track.frames.len() as f64;
                    e.playing.store(false, Ordering::Release);
                }
            }
        }
        e.position.store(pos.to_bits(), Ordering::Release);
    }

    /// Analysis of the sound that has just been played: bands, level, attacks. The samples fed
    /// to the analyzer are those between the last call and the current position.
    pub fn analyze(&mut self) -> Snapshot {
        let n = self.track.frames.len();
        let pos = (self.state.position() as usize).min(n);
        let f = self.track.sample_rate as usize;
        if pos < self.analysis_pos || pos - self.analysis_pos > f / 2 {
            // Seek (seek, loop) or large lag: start again from a fresh window.
            self.analyzer = Analyzer::new(self.track.sample_rate);
            self.analysis_pos = pos.saturating_sub(WINDOW);
        }
        let block: Vec<f32> = (self.analysis_pos..pos).map(|i| self.track.mono(i)).collect();
        self.analysis_pos = pos;
        let measure = if !block.is_empty() {
            self.analyzer.push(&block)
        } else if !self.is_playing() {
            // Paused (or finished): silence for the elapsed time, the attacks fall back.
            let zeros = ((self.recent_dt.min(0.1) * f as f64) as usize).max(STEP);
            self.analyzer.push(&vec![0.0; zeros])
        } else {
            None
        };
        Snapshot::from_measure(&measure.unwrap_or_else(|| self.analyzer.measure()))
    }
}

/// Transport phases of a track at `position` seconds: `(beats, beat, bar, pulse)`.
///
/// - `beats`: position in quarter notes, `(position - offset) * bpm / 60`;
/// - `beat` and `bar`: phases from 0 to 1 within the quarter note and within the bar of
///   `signature` quarter notes;
/// - `pulse`: 1 on each beat then linear decay over `release` seconds (of playback at speed
///   `speed`, like the Ableton transport).
pub fn transport(
    position: f64,
    bpm: f64,
    offset: f64,
    signature: f64,
    release: f64,
    speed: f64,
) -> (f64, f32, f32, f32) {
    let beats = (position - offset) * bpm / 60.0;
    let phase = beats.rem_euclid(1.0);
    let bar = (beats / signature.max(1.0)).rem_euclid(1.0);
    let real_tempo = (bpm * speed).max(1e-3);
    let since = phase * 60.0 / real_tempo;
    let pulse = if release <= 0.0 { 0.0 } else { (1.0 - since / release).clamp(0.0, 1.0) };
    (beats, phase as f32, bar as f32, pulse as f32)
}

fn device_name(d: &cpal::Device) -> String {
    d.description().map(|desc| desc.name().to_string()).unwrap_or_default()
}

/// Names of the audio outputs of the machine (empty without a sound card).
pub fn outputs() -> Vec<String> {
    match cpal::default_host().output_devices() {
        Ok(it) => it.map(|d| device_name(&d)).collect(),
        Err(_) => Vec::new(),
    }
}

fn open_stream(output_name: &str, track: Arc<Track>, state: Arc<State>) -> Result<cpal::Stream, String> {
    let host = cpal::default_host();
    let device = if output_name.is_empty() {
        host.default_output_device().ok_or_else(|| projekt_i18n::t!("audio.output.no_default"))?
    } else {
        host.output_devices()
            .map_err(|e| projekt_i18n::t!("audio.output.list_failed", e = e))?
            .find(|d| device_name(d) == output_name)
            .ok_or_else(|| projekt_i18n::t!("audio.output.not_found", output_name = output_name))?
    };
    let config = device.default_output_config().map_err(|e| projekt_i18n::t!("audio.output.config_failed", e = e))?;
    let sample_rate = config.sample_rate();
    let channels = usize::from(config.channels()).max(1);
    let format = config.sample_format();
    log::info!(
        target: TARGET,
        "opening output device \"{}\": {}",
        device_name(&device),
        diagnostic::format_text(sample_rate, config.channels(), &format!("{format:?}"))
    );
    let config: cpal::StreamConfig = config.into();
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, &config, channels, sample_rate, track, state),
        SampleFormat::I16 => build::<i16>(&device, &config, channels, sample_rate, track, state),
        SampleFormat::U16 => build::<u16>(&device, &config, channels, sample_rate, track, state),
        SampleFormat::I32 => build::<i32>(&device, &config, channels, sample_rate, track, state),
        other => Err(projekt_i18n::t!("audio.sample_format_unsupported", other = format!("{other:?}"))),
    }?;
    stream.play().map_err(|e| projekt_i18n::t!("audio.output.start_failed", e = e))?;
    Ok(stream)
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    output_rate: u32,
    track: Arc<Track>,
    state: Arc<State>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let state_error = state.clone();
    let data = move |output: &mut [T], _: &cpal::OutputCallbackInfo| {
        fill(output, channels, output_rate, &track, &state);
    };
    let on_error = move |e: cpal::Error| state_error.on_error(&e);
    device
        .build_output_stream(config.clone(), data, on_error, None)
        .map_err(|e| projekt_i18n::t!("audio.output.open_failed", e = e))
}

/// Body of the audio callback: writes the next block and advances the position.
fn fill<T: SizedSample + FromSample<f32>>(
    output: &mut [T],
    channels: usize,
    output_rate: u32,
    track: &Track,
    state: &State,
) {
    let mut pos = match state.take_seek() {
        Some(s) => s,
        None => f64::from_bits(state.position.load(Ordering::Acquire)),
    };
    let looping = state.looping.load(Ordering::Relaxed);
    let frame_step = f64::from(state.speed()) * f64::from(track.sample_rate) / f64::from(output_rate.max(1));
    let gain = state.gain();
    let mut playing_now = state.playing.load(Ordering::Acquire);
    for frame in output.chunks_mut(channels) {
        let [g, d] = if playing_now && pos < track.frames.len() as f64 {
            let e = sample_at(track, pos, looping);
            [e[0] * gain, e[1] * gain]
        } else {
            [0.0, 0.0]
        };
        if playing_now {
            pos += frame_step;
            match normalize(pos, track.frames.len(), looping) {
                Some(p) => pos = p,
                None => {
                    pos = track.frames.len() as f64;
                    playing_now = false;
                    state.playing.store(false, Ordering::Release);
                }
            }
        }
        for (k, s) in frame.iter_mut().enumerate() {
            let v = match (channels, k) {
                (1, _) => 0.5 * (g + d),
                (_, 0) => g,
                (_, 1) => d,
                _ => 0.0,
            };
            *s = T::from_sample(v);
        }
    }
    // A seek that arrived during this block wins over the computed position.
    if state.seek.load(Ordering::Acquire) == f64::NAN.to_bits() {
        state.position.store(pos.to_bits(), Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;
    use std::process::Command;

    const SR: u32 = 44_100;

    /// Track of `seconds`: a click (5 ms wide pulse) on each beat at `bpm`, after `offset`
    /// seconds of silence.
    fn clicks(bpm: f32, offset: f32, seconds: f32) -> Track {
        let n = (seconds * SR as f32) as usize;
        let period = 60.0 / bpm;
        let frames = (0..n)
            .map(|i| {
                let t = i as f32 / SR as f32 - offset;
                let inside = t >= 0.0 && (t % period) < 0.005;
                let v = if inside { 0.8 * (2.0 * PI * 1000.0 * t).sin() } else { 0.0 };
                [v, v]
            })
            .collect();
        Track { sample_rate: SR, frames }
    }

    /// Instants (s) of attack onsets (all bands) while playing the player in 10 ms steps.
    fn attack_instants(l: &mut FilePlayer, seconds: f64) -> Vec<f64> {
        let mut instants = Vec::new();
        let mut high = false;
        l.play();
        let mut t = 0.0;
        while t < seconds {
            l.advance(0.01);
            t += 0.01;
            let i = l.analyze();
            let max = i.bass_attack.max(i.mids_attack).max(i.treble_attack);
            if max > 0.5 && !high {
                instants.push(l.position());
            }
            high = max > 0.3;
        }
        instants
    }

    #[test]
    fn internal_clock_advances_loops_and_stops() {
        let mut l = FilePlayer::from_track(clicks(120.0, 0.0, 2.0));
        assert!(!l.is_output_open());
        l.advance(0.5);
        assert_eq!(l.position(), 0.0, "when paused, the position does not move");
        l.play();
        l.advance(0.5);
        assert!((l.position() - 0.5).abs() < 1e-6);
        l.set_speed(2.0);
        l.advance(0.5);
        assert!((l.position() - 1.5).abs() < 1e-6);
        l.advance(0.5);
        assert!(!l.is_playing(), "end reached without loop");
        assert!((l.position() - 2.0).abs() < 1e-6);
        l.play();
        assert!(l.position().abs() < 1e-6, "restarted from the end: starts over");
        l.set_loop(true);
        l.set_speed(1.0);
        l.advance(2.5);
        assert!(l.is_playing());
        assert!((l.position() - 0.5).abs() < 1e-3, "{}", l.position());
        l.seek(1.25);
        assert!((l.position() - 1.25).abs() < 1e-6, "seek visible immediately");
        l.advance(0.25);
        assert!((l.position() - 1.5).abs() < 1e-6);
        l.seek(99.0);
        assert!((l.position() - 2.0).abs() < 1e-6, "clamped to the duration");
    }

    #[test]
    fn transport_beats_phases_and_pulse() {
        // 120 bpm, first beat at 0.25 s, position 1.5 s: 1.25 s * 2 = 2.5 quarter notes.
        let (beats, beat, bar, pulse) = transport(1.5, 120.0, 0.25, 4.0, 0.5, 1.0);
        assert!((beats - 2.5).abs() < 1e-9);
        assert!((beat - 0.5).abs() < 1e-6);
        assert!((bar - 0.625).abs() < 1e-6);
        // 0.25 s since the beat, release 0.5 s.
        assert!((pulse - 0.5).abs() < 1e-6);
        // On a beat: pulse at 1; double speed: the decay goes twice as fast.
        assert!((transport(0.5, 120.0, 0.0, 4.0, 0.5, 1.0).3 - 1.0).abs() < 1e-6);
        assert!((transport(0.625, 120.0, 0.0, 4.0, 0.5, 2.0).3 - 0.875).abs() < 1e-6);
        // Before the offset: negative beats, phases stay within 0..1.
        let (b, p, m, _) = transport(0.0, 120.0, 0.25, 4.0, 0.5, 1.0);
        assert!(b < 0.0 && (0.0..1.0).contains(&p) && (0.0..1.0).contains(&m));
    }

    #[test]
    fn attacks_on_the_beats_of_a_120_bpm_track() {
        let mut l = FilePlayer::from_track(clicks(120.0, 0.0, 3.2));
        let instants = attack_instants(&mut l, 3.1);
        // One click every 0.5 s: at 0 (maybe missed, empty analyzer), 0.5, 1, 1.5...
        let expected = [0.5, 1.0, 1.5, 2.0, 2.5, 3.0];
        for a in expected {
            assert!(instants.iter().any(|t| (t - a).abs() < 0.04), "attack expected at {a} s: {instants:?}");
        }
        assert!(instants.iter().all(|t| (t % 0.5).min(0.5 - t % 0.5) < 0.04), "attack off the beat: {instants:?}");
    }

    #[test]
    fn analysis_follows_the_sound_and_falls_back_when_paused() {
        let n = SR as usize;
        let frames = (0..n).map(|i| [0.5 * (2.0 * PI * 60.0 * i as f32 / SR as f32).sin(); 2]).collect();
        let mut l = FilePlayer::from_track(Track { sample_rate: SR, frames });
        l.play();
        for _ in 0..50 {
            l.advance(0.01);
            l.analyze();
        }
        let i = l.analyze();
        assert!(i.bass > 0.9 && i.mids < 0.2 && i.treble < 0.2, "{i:?}");
        assert!(i.level > 0.3, "level {}", i.level);
        // Pause: no new sample, the level falls back to zero.
        l.pause();
        let mut last = i;
        for _ in 0..30 {
            l.advance(0.02);
            last = l.analyze();
        }
        assert!(last.level < 0.05 && last.bass < 0.2, "{last:?}");
    }

    /// File generated by ffmpeg (without ffmpeg, the test is skipped). Returns `None` if ffmpeg is missing.
    fn generate(name: &str, filter: &str, duration: f32) -> Option<std::path::PathBuf> {
        let dir = std::env::temp_dir().join(format!("projekt-audio-tests-{}", std::process::id()));
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(name);
        let ok = Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-f", "lavfi", "-i", filter, "-t", &duration.to_string()])
            .args(["-ar", "44100", "-ac", "2"])
            .arg(&path)
            .status()
            .ok()?
            .success();
        ok.then_some(path)
    }

    /// Clicks at 120 bpm: a 1 kHz burst of 5 ms every 0.5 s, silence in between.
    const CLICKS_120: &str = "aevalsrc='0.8*sin(2*PI*1000*t)*lt(mod(t,0.5),0.005)':s=44100:d=3";

    fn check_clicks(name: &str) {
        let Some(path) = generate(name, CLICKS_120, 3.0) else {
            eprintln!("test skipped: ffmpeg unavailable");
            return;
        };
        let track = decode_file(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(track.sample_rate, 44_100, "{name}");
        assert!((track.duration() - 3.0).abs() < 0.1, "{name}: duration {}", track.duration());
        let mut l = FilePlayer::from_track(track);
        let instants = attack_instants(&mut l, 2.9);
        for a in [0.5, 1.0, 1.5, 2.0, 2.5] {
            assert!(instants.iter().any(|t| (t - a).abs() < 0.06), "{name}: attack expected at {a} s: {instants:?}");
        }
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn wav_generated_by_ffmpeg() {
        check_clicks("clics.wav");
    }

    #[test]
    fn mp3_generated_by_ffmpeg() {
        check_clicks("clics.mp3");
    }

    #[test]
    fn flac_and_ogg_generated_by_ffmpeg_are_decoded() {
        for name in ["sinus.flac", "sinus.ogg"] {
            let Some(path) = generate(name, "sine=frequency=440:duration=1", 1.0) else {
                eprintln!("test skipped: ffmpeg unavailable or without encoder for {name}");
                continue;
            };
            let track = decode_file(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!((track.duration() - 1.0).abs() < 0.1, "{name}");
            std::fs::remove_file(path).ok();
        }
    }

    #[test]
    fn missing_or_unreadable_file_gives_an_error() {
        assert!(decode_file(Path::new("/projekt/absent.mp3")).is_err());
        let dir = std::env::temp_dir().join(format!("projekt-audio-faux-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("faux.mp3");
        std::fs::write(&fake, b"ceci n'est pas de l'audio").unwrap();
        assert!(decode_file(&fake).is_err());
        std::fs::remove_file(fake).ok();
    }

    #[test]
    fn missing_output_keeps_the_internal_clock() {
        let mut l = FilePlayer::from_track(clicks(120.0, 0.0, 1.0));
        assert!(l.open_output("projekt-test-sortie-absente").is_err());
        assert!(l.output_error().is_some());
        l.play();
        l.advance(0.25);
        assert!((l.position() - 0.25).abs() < 1e-6);
    }

    #[test]
    fn output_xrun_keeps_the_output_and_device_loss_drops_it() {
        let state = State::new();
        state.on_error(&cpal::Error::new(cpal::ErrorKind::Xrun));
        assert!(state.output_alive.load(Ordering::Acquire));
        assert_eq!(state.xruns.load(Ordering::Relaxed), 1);
        state.on_error(&cpal::Error::new(cpal::ErrorKind::DeviceNotAvailable));
        assert!(!state.output_alive.load(Ordering::Acquire));
    }
}
