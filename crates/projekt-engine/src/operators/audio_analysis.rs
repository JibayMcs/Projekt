//! `audio.analysis`: channels of an audio input (see `projekt_audio`). Channels: `bass`,
//! `mids`, `treble`, `level`, `bass_attack`, `mids_attack`, `treble_attack`.
//!
//! Two sources, chosen by the `source` parameter:
//! - `Device` (default, existing projects): the input is only opened at the first
//!   evaluation of a node of this type: with no node, no microphone is opened. It is shared
//!   between the nodes that ask for the same device. With no usable device (absent,
//!   refused, not found), the node reports the error on its panel and tries to open the input again
//!   every [`RETRY_DELAY`] as long as it is not open. While it is not open,
//!   the channels are not provided and links to these channels keep their base value.
//! - `File`: an audio file (`file`, path relative to the project) analyzed by
//!   [`projekt_audio::FilePlayer`]. It is decoded in a background thread (rendering does not
//!   wait), played on the default audio output if `muted` is false, and analyzed on an
//!   internal clock otherwise (analysis only, the music is played elsewhere). `readback` and `loop` set the
//!   transport. The `play`, `pause` and `seek` commands (see `Engine::command`) act
//!   on the file. A missing or unreadable file puts the node in error.
//!
//! `gain` and `smoothing` apply to the bands and the level in both sources; the attacks
//! are returned as they are (they already decay on their own).

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use projekt_audio::{AudioInput, FilePlayer, CHANNEL_NAMES, Track};

use crate::files::resolve_path;
use crate::{Context, Operator, Params, OpResult, operator};

/// Continuous channels (bands and level), smoothed; the next three are the attacks.
const CONTINUOUS: usize = 4;

/// Number of channels published by an analysis (bands, level, attacks).
const CHANNEL_COUNT: usize = CHANNEL_NAMES.len();

/// Index of the `level` channel in [`CHANNEL_NAMES`].
const LEVEL_INDEX: usize = 3;

/// Value of the `source` parameter for a file (0 = device, the default value).
const FILE_SOURCE: i32 = 1;

/// Delay between two attempts to open an input that is not open.
pub const RETRY_DELAY: Duration = Duration::from_secs(2);

/// True if a new attempt to open is due (never tried, or the last attempt dating
/// back at least [`RETRY_DELAY`]).
pub fn retry_due(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|t| now.saturating_duration_since(t) >= RETRY_DELAY)
}

/// Analyzed file (File source): decoded in a background thread, then read by a
/// [`FilePlayer`].
#[derive(Default)]
struct AnalyzedFile {
        /// Value of the `file` parameter loaded or being loaded.
    name: String,
        /// Decoding result, awaited without blocking rendering.
    loading: Option<Receiver<Result<Track, String>>>,
    player: Option<FilePlayer>,
        /// Reason for the decoding failure (missing or unreadable file), kept until the next
        /// change of `file`.
    failure: Option<String>,
        /// Last attempt to open the audio output.
    last_output_attempt: Option<Instant>,
        /// Previous value of `readback`, to act only when it changes.
    prev_playing: Option<bool>,
}

impl AnalyzedFile {
        /// Restarts from `name`: background-thread decoding (nothing if the name is empty).
    fn load(&mut self, name: &str, project_folder: Option<&Path>) {
        *self = Self { name: name.to_string(), ..Self::default() };
        let path = resolve_path(name, project_folder);
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("projekt-audio-analysis-decoding".into()).spawn(move || {
            let _ = tx.send(projekt_audio::decode_file(&path));
        });
        match spawned {
            Ok(_) => self.loading = Some(rx),
            Err(e) => self.failure = Some(projekt_i18n::t!("engine.audio.decode_thread_failed", e = e)),
        }
    }

        /// Fetches the decoding result if it is ready.
    fn poll(&mut self) {
        let Some(rx) = self.loading.as_ref() else { return };
        let received = rx.try_recv();
        match received {
            Ok(Ok(track)) => {
                self.player = Some(FilePlayer::from_track(track));
                self.loading = None;
            }
            Ok(Err(e)) => {
                self.failure = Some(projekt_i18n::t!("engine.audio.file_error", name = self.name, e = e));
                self.loading = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.failure = Some(projekt_i18n::t!("engine.audio.file_decode_interrupted", name = self.name));
                self.loading = None;
            }
        }
    }
}

#[derive(Default)]
struct AudioAnalysis {
        /// Requested device and its shared input (`None`: waiting for a new attempt).
    input: Option<(String, Arc<AudioInput>)>,
        /// Last attempt to open the input.
    last_attempt: Option<Instant>,
        /// Reason for the last opening failure, shown on the node until the next success.
    failure: Option<String>,
        /// Smoothed values of the continuous channels.
    smoothed: [f32; CONTINUOUS],
        /// File of the File source (empty in Device source).
    file: AnalyzedFile,
        /// Level captured before gain, read at the last evaluation (`None` if nothing is open).
    raw_level: Option<f32>,
}

impl AudioAnalysis {
        /// Values of a device's input (Device source).
    fn device_values(&mut self, device: &str, now: Instant) -> Result<[f32; CHANNEL_COUNT], String> {
                // Device change: new input, immediate attempt.
        if self.input.as_ref().is_some_and(|(p, _)| p != device) {
            self.input = None;
            self.last_attempt = None;
        }
                // Failed input: let go of it (a new attempt opens a fresh input, see `shared`)
                // and keep the reason for the panel.
        if let Some((_, e)) = self.input.as_ref()
            && !e.is_open()
            && let Some(reason) = e.error()
        {
            self.failure = Some(reason);
            self.input = None;
        }
        if self.input.is_none() && retry_due(self.last_attempt, now) {
            let input = projekt_audio::shared(device);
            self.input = Some((device.to_string(), input));
            self.last_attempt = Some(now);
        }
        let name = if device.is_empty() { projekt_i18n::t!("engine.audio.default_device") } else { device.to_string() };
        let Some((_, input)) = self.input.as_ref() else {
            let next_in = self.last_attempt.map_or(0.0, |t| {
                RETRY_DELAY.saturating_sub(now.saturating_duration_since(t)).as_secs_f32()
            });
            let reason = self.failure.as_deref().map_or_else(|| projekt_i18n::t!("engine.audio.open_impossible"), str::to_string);
            return Err(projekt_i18n::t!("engine.audio.input_retry", name = name, reason = reason, next_in = format!("{next_in:.0}")));
        };
        if !input.is_open() {
            return Err(projekt_i18n::t!("engine.audio.input_opening", name = name));
        }
        self.failure = None;
        Ok(input.snapshot().values())
    }

        /// Values of the file (File source): background decoding, audio output if `muted` is false,
        /// transport and analysis of the player.
    fn file_values(&mut self, ctx: &Context<'_>, now: Instant) -> Result<[f32; CHANNEL_COUNT], String> {
        let name = ctx.params.text("file");
        if name.trim().is_empty() {
            return Err(projekt_i18n::t!("engine.audio.no_file_chosen"));
        }
        if name != self.file.name {
            self.file.load(&name, ctx.project_folder);
        }
        self.file.poll();
        if let Some(e) = self.file.failure.as_ref() {
            return Err(e.clone());
        }
        let Some(player) = self.file.player.as_mut() else {
            return Err(projekt_i18n::t!("engine.audio.file_loading", name = name));
        };

        player.set_loop(ctx.params.bool("loop"));
        if ctx.params.bool("muted") {
                        // Analysis only: the internal clock advances the file, without sound.
            player.close_output();
        } else if !player.is_output_open() && retry_due(self.file.last_output_attempt, now) {
                        // Default output; with no sound card, the internal clock takes over.
            let _ = player.open_output("");
            self.file.last_output_attempt = Some(now);
        }
        let readback = ctx.params.bool("playing");
        if self.file.prev_playing != Some(readback) {
            if readback {
                player.play();
            } else {
                player.pause();
            }
            self.file.prev_playing = Some(readback);
        }
        player.update(now);
        Ok(player.analyze().values())
    }
}

impl Operator for AudioAnalysis {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let gain = ctx.params.float("gain").max(0.0);
        let smoothing = ctx.params.float("smoothing").clamp(0.0, 0.99);
        let now = Instant::now();
                // Reset: stays `Some` only if the input really captures during this evaluation.
        self.raw_level = None;

        let values = if ctx.params.int("source") == FILE_SOURCE {
                        // The microphone is no longer held in File source.
            self.input = None;
            self.last_attempt = None;
            self.file_values(ctx, now)?
        } else {
                        // Back to the Device source: the file is unloaded.
            if !self.file.name.is_empty() {
                self.file = AnalyzedFile::default();
            }
            let device = ctx.params.text("device");
            let values = self.device_values(&device, now)?;
            self.raw_level = Some(values[LEVEL_INDEX]);
            values
        };

        let mut channels = Vec::with_capacity(CHANNEL_COUNT);
        for (i, (name, v)) in CHANNEL_NAMES.iter().zip(values).enumerate() {
            let shown = if i < CONTINUOUS {
                let target = (v * gain).clamp(0.0, 1.0);
                self.smoothed[i] = smoothing * self.smoothed[i] + (1.0 - smoothing) * target;
                self.smoothed[i]
            } else {
                v
            };
            channels.push((name.to_string(), shown));
        }
        Ok(OpResult::Channels(channels))
    }

    fn captured_level(&self) -> Option<f32> {
        self.raw_level
    }

    fn info(&self) -> Option<String> {
        if self.file.loading.is_some() {
            return Some(projekt_i18n::t!("engine.audio.loading_file"));
        }
        let l = self.file.player.as_ref()?;
        let output = match (l.is_output_open(), l.output_error()) {
            (true, _) => projekt_i18n::t!("engine.audio.output_open"),
            (false, Some(e)) => projekt_i18n::t!("engine.audio.silent_clock_error", e = e),
            (false, None) => projekt_i18n::t!("engine.audio.silent_clock"),
        };
        Some(format!("{:.1} s, {} Hz, {output}", l.duration(), l.sample_rate()))
    }

    fn command(&mut self, name: &str, value: f32) -> Result<(), String> {
        let l = self
            .file
            .player
            .as_mut()
            .ok_or_else(|| projekt_i18n::t!("engine.audio.no_file_loaded_required"))?;
        match name {
            "play" => l.play(),
            "pause" => l.pause(),
            "seek" => l.seek(f64::from(value)),
            other => return Err(projekt_i18n::t!("engine.audio.unknown_command", other = other)),
        }
        Ok(())
    }
}

operator!("audio.analysis", AudioAnalysis);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};
    use std::process::Command;

    #[test]
    fn retry_follows_the_delay() {
        let t0 = Instant::now();
        assert!(retry_due(None, t0), "never tried: immediate attempt");
        assert!(!retry_due(Some(t0), t0 + Duration::from_millis(1999)));
        assert!(retry_due(Some(t0), t0 + RETRY_DELAY));
    }

    #[test]
    fn without_device_the_error_is_reported_and_retried() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "audio.analysis");
        param(
            &mut g,
            n,
            "device",
            ParamValue::Text("projekt-test-peripherique-absent".into()),
        );
                // Old project: without `source`, the node stays on the device.
                // The opening thread fails quickly: the error reaches the node, with no channels.
        let mut reported = false;
        for i in 0..500 {
                        // A different time on each frame, as in the application (time-dependent node).
            e.evaluate(g.graph(), i as f32 * 0.016, &[n]).unwrap();
            if e.error(n).is_some_and(|m| m.contains("nouvel essai")) {
                reported = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(reported, "error on the node: {:?}", e.error(n));
        assert!(e.error(n).unwrap().contains("projekt-test-peripherique-absent"));
        assert!(!e.error(n).unwrap().contains("file"), "not the File source");
        assert!(e.channels(n).is_empty(), "no channels without an input");
    }

        /// File generated by ffmpeg (without ffmpeg, the test is skipped).
    fn test_file(name: &str) -> Option<std::path::PathBuf> {
        let d = std::env::temp_dir().join(format!("projekt-analyse-fichier-{}", std::process::id()));
        std::fs::create_dir_all(&d).ok()?;
        let p = d.join(name);
        let ok = Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
            .arg("aevalsrc='0.8*sin(2*PI*1000*t)*lt(mod(t,0.5),0.005)':s=44100:d=3")
            .args(["-ar", "44100", "-ac", "2"])
            .arg(&p)
            .status()
            .ok()?
            .success();
        ok.then_some(p)
    }

    /// File source: a burst every 0.5 s, analyzed muted. The file is analyzed on its own timeline
    /// (steps of 2 ms of simulated time, no wall clock): the result does not depend on the load of
    /// the machine. The attacks must fall on a 0.5 s grid, and the level must rise: each 5 ms click
    /// is seen by the level of the analysis window that follows it.
    #[test]
    fn file_source_gives_attacks_at_the_right_times() {
        let Some(path) = test_file("clics.wav") else {
            eprintln!("test skipped: ffmpeg unavailable");
            return;
        };
        let track = projekt_audio::decode_file(&path);
        std::fs::remove_file(&path).ok();
        let mut player = projekt_audio::FilePlayer::from_track(track.expect("the generated file decodes"));
        player.play();
        let index = |name: &str| CHANNEL_NAMES.iter().position(|n| *n == name).expect("channel");
        let (level, attack_channels) = (index("level"), [index("bass_attack"), index("mids_attack"), index("treble_attack")]);
        const STEP: f64 = 0.002;
        let mut attacks: Vec<f64> = Vec::new();
        let mut up = false;
        let mut seen_level = 0.0f32;
        let mut now = 0.0f64;
        while now < 2.6 {
            now += STEP;
            player.advance(STEP);
            let values = player.analyze().values();
            seen_level = seen_level.max(values[level]);
            let max = attack_channels.iter().map(|&i| values[i]).fold(0.0f32, f32::max);
            if max > 0.5 && !up {
                attacks.push(now);
            }
            up = max > 0.3;
        }

        assert!(attacks.len() >= 3, "too few attacks: {attacks:?}");
        let first = attacks[0];
        // The analyzer sees each burst with the same delay: the grid is kept up to the step.
        let tolerance = 0.05;
        for a in &attacks {
            let d = (a - first) / 0.5;
            assert!(
                (d - d.round()).abs() * 0.5 < tolerance,
                "attack off the 0.5 s grid (tolerance {tolerance:.3} s): {attacks:?}"
            );
        }
        assert!(seen_level > 0.1, "level never rose: the file was not analyzed ({seen_level})");
    }

        /// Missing file: readable error on the node, no channels and no rendering blocking.
    #[test]
    fn missing_file_gives_an_error_without_blocking() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "audio.analysis");
        param(&mut g, n, "source", ParamValue::Int(FILE_SOURCE));
        param(&mut g, n, "file", ParamValue::Text("/projekt/absent-analyse.mp3".into()));
        let mut reported = false;
        for i in 0..500 {
            let start = Instant::now();
            e.evaluate(g.graph(), i as f32 * 0.016, &[n]).unwrap();
            assert!(start.elapsed() < Duration::from_millis(500), "rendering must not wait for decoding");
            if e.error(n).is_some() {
                reported = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(reported, "error expected on the node");
        assert!(e.error(n).unwrap().contains("absent-analyse.mp3"), "{:?}", e.error(n));
        assert!(e.channels(n).is_empty(), "no channels without a file");
    }

        /// With no file chosen, the File source reports what is missing (no decoding).
    #[test]
    fn file_source_without_name_gives_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "audio.analysis");
        param(&mut g, n, "source", ParamValue::Int(FILE_SOURCE));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some_and(|m| m.contains("aucun fichier")), "{:?}", e.error(n));
        assert!(e.command(n, "pause", 0.0).is_err());
    }
}
