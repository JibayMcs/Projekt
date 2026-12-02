//! `audio.player`: reads an audio file (mp3, wav, flac, ogg), plays it on an audio output
//! and publishes transport and analysis of the file's sound (see `projekt_audio::FilePlayer`).
//!
//! Channels: `playing` (0/1), `bpm`, `beats`, `beat`, `bar`, `pulse` (same names and same
//! meaning as `ableton.transport`, the node can replace it in a graph), `position` and
//! `duration` (seconds), then the analysis: `bass`, `mids`, `treble`, `level`,
//! `bass_attack`, `mids_attack`, `treble_attack`.
//!
//! - The file is decoded in a background thread; with no file or while loading, the
//!   channels are 0. An unreadable file puts the node in error.
//! - With no audio output (no sound card, Xvfb, device not found or lost) an internal clock
//!   advances playback; the output is retried every
//!   [`RETRY_DELAY`].
//! - `readback` and `start` act when their value changes (so a link driving them
//!   works): `play`, `pause` and `seek` can also be sent through
//!   [`crate::Engine::command`] (interface, MCP), without touching the parameters.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use projekt_audio::{FilePlayer, CHANNEL_NAMES, Track};

use crate::files::resolve_path;
use crate::{Context, Operator, Params, OpResult, operator};

/// Delay between two attempts to open the audio output.
pub const RETRY_DELAY: Duration = Duration::from_secs(5);

const TRANSPORT_CHANNELS: [&str; 8] = ["playing", "bpm", "beats", "beat", "bar", "pulse", "position", "duration"];

struct Loading {
    file: String,
    received: Receiver<Result<Track, String>>,
}

#[derive(Default)]
struct AudioPlayer {
    player: Option<FilePlayer>,
        /// File (parameter value) of the player loaded or being loaded.
    file: String,
    loading: Option<Loading>,
    failure: Option<String>,
        /// Output requested by the last `device` and date of the last attempt.
    device: Option<String>,
    last_attempt: Option<Instant>,
        /// Previous values of `readback` and `start`, to act only when they change.
    prev_playing: Option<bool>,
    prev_start: Option<f32>,
}

impl AudioPlayer {
    fn start_loading(&mut self, file: &str, ctx: &Context<'_>) {
        self.player = None;
        self.failure = None;
        self.loading = None;
        self.file = file.to_string();
        self.device = None;
        self.prev_playing = None;
        self.prev_start = None;
        if file.trim().is_empty() {
            return;
        }
        let path = resolve_path(file, ctx.project_folder);
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("projekt-audio-decoding".into()).spawn(move || {
            let _ = tx.send(projekt_audio::decode_file(&path));
        });
        match spawned {
            Ok(_) => self.loading = Some(Loading { file: file.to_string(), received: rx }),
            Err(e) => self.failure = Some(projekt_i18n::t!("engine.audio.decode_thread_failed", e = e)),
        }
    }

    fn poll_loading(&mut self) {
        let Some(c) = self.loading.as_ref() else { return };
        match c.received.try_recv() {
            Ok(Ok(track)) => {
                self.player = Some(FilePlayer::from_track(track));
                self.loading = None;
            }
            Ok(Err(e)) => {
                self.failure = Some(projekt_i18n::t!("engine.audio.player_file_error", file = c.file, e = e));
                self.loading = None;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                self.failure = Some(projekt_i18n::t!("engine.audio.player_decode_interrupted", file = c.file));
                self.loading = None;
            }
        }
    }
}

impl Operator for AudioPlayer {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let file = ctx.params.text("file");
        if file != self.file {
            self.start_loading(&file, ctx);
        }
        self.poll_loading();
        if let Some(e) = self.failure.as_ref() {
            return Err(e.clone());
        }
        // Offline (video export) the clock is the project time and no sound is played.
        let now = ctx.now();
        let bpm = f64::from(ctx.params.float("tempo")).max(1.0);
        let speed = f64::from(ctx.params.float("speed").max(0.0));
        let Some(player) = self.player.as_mut() else {
            return Ok(OpResult::Channels(
                TRANSPORT_CHANNELS.iter().chain(CHANNEL_NAMES.iter()).map(|n| (n.to_string(), 0.0)).collect(),
            ));
        };

        let device = ctx.params.text("device");
        let changed = self.device.as_ref().is_none_or(|d| *d != device);
        let due_for_retry = !player.is_output_open()
            && self.last_attempt.is_none_or(|t| now.saturating_duration_since(t) >= RETRY_DELAY);
        if ctx.offline() {
            if player.is_output_open() {
                player.close_output();
            }
        } else if changed || due_for_retry {
                        // The failure is not a node error: the internal clock takes over.
            let _ = player.open_output(&device);
            self.device = Some(device);
            self.last_attempt = Some(now);
        }

        player.set_loop(ctx.params.bool("loop"));
        player.set_speed(speed as f32);
        player.set_volume(ctx.params.float("volume"));
        player.set_muted(ctx.params.bool("muted"));
        let start = ctx.params.float("start");
        if self.prev_start != Some(start) {
            player.seek(f64::from(start));
            self.prev_start = Some(start);
        }
        let readback = ctx.params.bool("playing");
        if self.prev_playing != Some(readback) {
            if readback {
                player.play();
            } else {
                player.pause();
            }
            self.prev_playing = Some(readback);
        }
        player.update(now);

        let (beats, beat, bar, pulse) = projekt_audio::transport(
            player.position(),
            bpm,
            f64::from(ctx.params.float("offset")),
            f64::from(ctx.params.int("signature").max(1)),
            f64::from(ctx.params.float("release")),
            speed,
        );
        let transport = [
            if player.is_playing() { 1.0 } else { 0.0 },
            (bpm * speed) as f32,
            beats as f32,
            beat,
            bar,
            pulse,
            player.position() as f32,
            player.duration() as f32,
        ];
        let analysis = player.analyze().values();
        Ok(OpResult::Channels(
            TRANSPORT_CHANNELS
                .iter()
                .chain(CHANNEL_NAMES.iter())
                .zip(transport.into_iter().chain(analysis))
                .map(|(name, v)| (name.to_string(), v))
                .collect(),
        ))
    }

    fn info(&self) -> Option<String> {
        if self.loading.is_some() {
            return Some(projekt_i18n::t!("engine.audio.loading_file"));
        }
        let l = self.player.as_ref()?;
        let output = match (l.is_output_open(), l.output_error()) {
            (true, _) => projekt_i18n::t!("engine.audio.output_open"),
            (false, Some(e)) => projekt_i18n::t!("engine.audio.silent_clock_error", e = e),
            (false, None) => projekt_i18n::t!("engine.audio.silent_clock"),
        };
        Some(format!("{:.1} s, {} Hz, {output}", l.duration(), l.sample_rate()))
    }

    fn command(&mut self, name: &str, value: f32) -> Result<(), String> {
        let l = self.player.as_mut().ok_or_else(|| projekt_i18n::t!("engine.audio.no_file_loaded"))?;
        match name {
            "play" => l.play(),
            "pause" => l.pause(),
            "seek" => l.seek(f64::from(value)),
            other => return Err(projekt_i18n::t!("engine.audio.unknown_command", other = other)),
        }
        Ok(())
    }
}

operator!("audio.player", AudioPlayer);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};
    use std::process::Command;

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap_or_else(|| panic!("channel {name}")).1
    }

    fn file(name: &str) -> Option<std::path::PathBuf> {
        let d = std::env::temp_dir().join(format!("projekt-player-{}", std::process::id()));
        std::fs::create_dir_all(&d).ok()?;
        let p = d.join(name);
        let ok = Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-f", "lavfi", "-i"])
            .arg("aevalsrc='0.8*sin(2*PI*1000*t)*lt(mod(t,0.5),0.005)':s=44100:d=4")
            .args(["-ar", "44100", "-ac", "2"])
            .arg(&p)
            .status()
            .ok()?
            .success();
        ok.then_some(p)
    }

        /// Evaluates the node until `ok` is true (decoding is in a background thread).
    fn wait_until(e: &mut crate::Engine, g: &History, n: NodeId, mut t: f32, ok: impl Fn(&crate::Engine) -> bool) -> f32 {
        for _ in 0..600 {
            t += 0.01;
            e.evaluate(g.graph(), t, &[n]).unwrap();
            if ok(e) {
                return t;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("condition never reached, error: {:?}", e.error(n));
    }

    #[test]
    fn wav_and_mp3_playback_gives_coherent_channels_without_audio_output() {
        let Some(mut e) = engine() else { return };
        for name in ["clics.wav", "clics.mp3"] {
            let Some(path) = file(name) else {
                eprintln!("test skipped: ffmpeg unavailable");
                return;
            };
            let mut g = History::new(Graph::new());
            let n = add_node(&mut g, "audio.player");
            param(&mut g, n, "file", ParamValue::Text(path.display().to_string()));
                        // Absent output: the test never plays sound and goes through the internal clock.
            param(&mut g, n, "device", ParamValue::Text("projekt-test-sortie-absente".into()));
            param(&mut g, n, "tempo", ParamValue::Float(120.0));
            param(&mut g, n, "loop", ParamValue::Bool(false));
            let t = wait_until(&mut e, &g, n, 0.0, |e| e.channels(n).iter().any(|(k, v)| k == "duration" && *v > 3.0));
            assert!(e.error(n).is_none(), "{name} : {:?}", e.error(n));
            assert!((channel(&e, n, "duration") - 4.0).abs() < 0.1, "{name}");
            assert_eq!(channel(&e, n, "playing"), 1.0);
            assert_eq!(channel(&e, n, "bpm"), 120.0);

                        // Wait for the position to exceed 1.2 s, then check the channels are coherent.
            wait_until(&mut e, &g, n, t, |e| e.channels(n).iter().any(|(k, v)| k == "position" && *v > 1.2));
            let pos = channel(&e, n, "position");
            assert!((channel(&e, n, "beats") - pos * 2.0).abs() < 1e-3, "{name} beats/position");
            assert!((channel(&e, n, "beat") - (pos * 2.0).fract()).abs() < 1e-3);
            assert!((channel(&e, n, "bar") - (pos * 2.0 / 4.0).fract()).abs() < 1e-3);
            for k in ["bass", "mids", "treble", "level", "bass_attack", "mids_attack", "treble_attack", "pulse"] {
                assert!((0.0..=1.0).contains(&channel(&e, n, k)), "{name} {k}");
            }

                        // Commands: pause freezes the position, seek moves it, play resumes.
            e.command(n, "pause", 0.0).unwrap();
            e.evaluate(g.graph(), 100.0, &[n]).unwrap();
            assert_eq!(channel(&e, n, "playing"), 0.0);
            e.command(n, "seek", 2.5).unwrap();
            e.evaluate(g.graph(), 101.0, &[n]).unwrap();
            assert!((channel(&e, n, "position") - 2.5).abs() < 1e-3);
            assert!((channel(&e, n, "beats") - 5.0).abs() < 1e-3);
            assert!(e.command(n, "danse", 0.0).is_err());
            std::fs::remove_file(path).ok();
        }
    }

    #[test]
    fn without_file_channels_are_zero_and_unreadable_file_is_an_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "audio.player");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_none());
        assert_eq!(channel(&e, n, "playing"), 0.0);
        assert_eq!(channel(&e, n, "bpm"), 0.0);
        assert!(e.command(n, "play", 0.0).is_err());
        param(&mut g, n, "file", ParamValue::Text("/projekt/absent.mp3".into()));
        wait_until(&mut e, &g, n, 0.0, |e| e.error(n).is_some());
        assert!(e.error(n).unwrap().contains("absent.mp3"));
    }
}
