//! Offline simulation of what a live session provides: tempo, Projekt Link FX slots, and where
//! the audio players are. Used by `--snapshot`, `snapshot_at` and `--export`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use projekt_audio::{Analyzer, CHANNEL_NAMES, Track};
use projekt_engine::{Engine, LinkSnapshot, LinkState, files::resolve_path};
use projekt_graph::{Graph, NodeId, ParamValue};
use projekt_i18n::t;
use projekt_link::TransportSnapshot;
use projekt_mcp::{Keys, LINK_SLOTS, LinkSlot, LinkSource, parse_values};

/// Tempo of the simulated transport when neither the caller nor the scene gives one.
pub const DEFAULT_BPM: f64 = 120.0;

/// Warmup of a snapshot of a scene with stateful nodes, when none is asked (seconds).
pub const DEFAULT_WARMUP: f64 = 4.0;

/// Rate of the analysis and level messages of the FX plugin (Hz).
const PLUGIN_RATE: f64 = 60.0;

/// Number of values of an analysis.
const ANALYSIS: usize = CHANNEL_NAMES.len();

fn number(graph: &Graph, node: NodeId, name: &str, default: f32) -> f32 {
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

fn has_file(graph: &Graph, node: NodeId) -> bool {
    matches!(graph.node(node).and_then(|n| n.params.get("file")), Some(ParamValue::Text(f)) if !f.trim().is_empty())
}

/// Tempo written in the scene: the one of the first `audio.player` with a file, otherwise the one
/// shared by the nodes that have a tempo (keyframes, clocks, patterns, subtitles...). A value of
/// 120 is the untouched default and says nothing; `None` if nodes disagree.
pub fn scene_tempo(graph: &Graph) -> Option<f64> {
    let said = |node: NodeId, name: &str| {
        let v = f64::from(number(graph, node, name, DEFAULT_BPM as f32));
        (v > 0.0 && (v - DEFAULT_BPM).abs() > 1e-3).then_some(v)
    };
    let player = graph.nodes().filter(|n| n.kind == "audio.player" && has_file(graph, n.id)).find_map(|n| said(n.id, "tempo"));
    if player.is_some() {
        return player;
    }
    let mut found: Option<f64> = None;
    for n in graph.nodes() {
        let name = match n.kind.as_str() {
            "channels.clock" | "channels.delay" | "channels.keyframes" | "channels.pattern" | "texture.subtitles" => "tempo",
            "channels.beat" => "bpm",
            _ => continue,
        };
        if let Some(v) = said(n.id, name) {
            if found.is_some_and(|f| (f - v).abs() > 1e-3) {
                return None;
            }
            found = Some(v);
        }
    }
    found
}

/// True if the scene has nodes whose result depends on the previous frames.
pub fn has_state(graph: &Graph) -> bool {
    graph.nodes().any(|n| {
        let positive = |name: &str| n.bindings.contains_key(name) || number(graph, n.id, name, 0.0) > 0.0;
        match n.kind.as_str() {
            "texture.feedback" | "texture.datamosh" | "texture.particles" | "texture.time_cache" | "texture.optical_flow"
            | "channels.smoothing" | "channels.spring" | "channels.delay" | "channels.envelope" | "channels.trigger"
            | "channels.counter" | "channels.beat" | "channels.timer" | "channels.speed" | "channels.lag"
            | "channels.hold" | "channels.script" => true,
            // The phase only depends on the previous frames when the rate is modulated.
            "channels.wave" => n.bindings.contains_key("frequency") || n.bindings.contains_key("tempo"),
            "texture.switch" | "channels.switch" => positive("fade"),
            "audio.analysis" | "texture.to_channels" => positive("smoothing"),
            // Scrolling history.
            "channels.to_texture" => positive("layout"),
            "channels.trail" => true,
            _ => false,
        }
    })
}

/// One message of the FX plugin.
#[derive(Clone, Copy, Debug, Default)]
struct Tick {
    analysis: [f32; ANALYSIS],
    rms: f32,
    peak: f32,
}

/// What the FX plugin sends while playing `track` from the start: the shared analysis of the mono
/// average, and the RMS and peak of the stereo signal, 60 times per second.
fn analyze_stem(track: &Track) -> Vec<Tick> {
    let rate = f64::from(track.sample_rate.max(1));
    let count = (track.duration() * PLUGIN_RATE).ceil() as usize;
    let mut analyzer = Analyzer::new(track.sample_rate);
    let mut start = 0;
    (1..=count)
        .map(|k| {
            let end = ((k as f64 * rate / PLUGIN_RATE).round() as usize).min(track.frames.len());
            let (mut sum, mut peak) = (0.0f64, 0.0f32);
            for (i, [l, r]) in track.frames[start..end].iter().enumerate() {
                analyzer.push_sample(track.mono(start + i));
                sum += f64::from(*l) * f64::from(*l) + f64::from(*r) * f64::from(*r);
                peak = peak.max(l.abs()).max(r.abs());
            }
            let rms = (sum / (2 * (end - start)).max(1) as f64).sqrt() as f32;
            start = end;
            Tick { analysis: analyzer.measure().values(), rms: rms.min(1.0), peak: peak.min(1.0) }
        })
        .collect()
}

/// Value of keys at `t` seconds: linear in between, held outside.
fn value_at(keys: &Keys, t: f64) -> f32 {
    let next = keys.partition_point(|(k, _)| *k <= t);
    match (next.checked_sub(1).map(|i| keys[i]), keys.get(next)) {
        (Some((a, x)), Some(&(b, y))) => x + (y - x) * ((t - a) / (b - a)) as f32,
        (Some((_, x)), None) => x,
        (None, Some(&(_, y))) => y,
        (None, None) => 0.0,
    }
}

enum SlotData {
    Stem(Vec<Tick>),
    Values(BTreeMap<String, Keys>),
}

/// The simulated Projekt Link slots, ready to be read at any instant of the song.
#[derive(Default)]
pub struct LinkSimulation {
    slots: Vec<(u8, SlotData)>,
}

/// A path as given to an option: relative to the project folder like the node files, otherwise
/// to the current folder (command line).
fn find_file(path: &Path, folder: Option<&Path>) -> PathBuf {
    let in_project = resolve_path(&path.to_string_lossy(), folder);
    if in_project.exists() || !path.exists() { in_project } else { path.to_path_buf() }
}

impl LinkSimulation {
    /// Decodes and analyzes the stems.
    pub fn load(slots: &[LinkSlot], folder: Option<&Path>) -> Result<Self, String> {
        let slots = slots
            .iter()
            .map(|s| {
                let data = match &s.source {
                    LinkSource::Values(v) => SlotData::Values(v.clone()),
                    LinkSource::File(path) => {
                        let path = find_file(path, folder);
                        let fail = |e: String| t!("simulation.error.slot_file", slot = s.slot, error = e);
                        if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
                            let text = std::fs::read_to_string(&path).map_err(|e| fail(e.to_string()))?;
                            let json = serde_json::from_str(&text).map_err(|e| fail(e.to_string()))?;
                            match parse_values(&json).map_err(|e| fail(e.to_string()))? {
                                LinkSource::Values(v) => SlotData::Values(v),
                                LinkSource::File(_) => return Err(fail(path.display().to_string())),
                            }
                        } else {
                            SlotData::Stem(analyze_stem(&projekt_audio::decode_file(&path).map_err(fail)?))
                        }
                    }
                };
                Ok((s.slot.clamp(1, LINK_SLOTS), data))
            })
            .collect::<Result<_, String>>()?;
        Ok(Self { slots })
    }

    /// Ableton state at `seconds` of the song, dated `at`, with the given transport.
    pub fn snapshot(&self, transport: TransportSnapshot, seconds: f64, at: Instant) -> LinkSnapshot {
        let mut state = LinkState::default();
        state.transport = transport;
        for (number, data) in &self.slots {
            let slot = &mut state.slots[usize::from(number - 1)];
            slot.kind = "fx".into();
            slot.last_hello = Some(at);
            // Age of the last message: the receiver lets the attacks decay over it.
            let mut age = 0.0;
            match data {
                SlotData::Stem(ticks) => {
                    // Silence before the start and after the end of the stem.
                    let k = (seconds.max(0.0) * PLUGIN_RATE + 1e-4).floor() as usize;
                    if let Some(tick) = k.checked_sub(1).and_then(|i| ticks.get(i)) {
                        (slot.analysis, slot.rms, slot.peak) = (tick.analysis, tick.rms, tick.peak);
                        age = (seconds - k as f64 / PLUGIN_RATE).max(0.0);
                    }
                }
                SlotData::Values(channels) => {
                    let get = |name: &str| channels.get(name).map(|k| value_at(k, seconds).clamp(0.0, 1.0));
                    for (value, name) in slot.analysis.iter_mut().zip(CHANNEL_NAMES) {
                        *value = get(name).unwrap_or(0.0);
                    }
                    slot.rms = get("rms").or_else(|| get("level")).unwrap_or(0.0);
                    slot.peak = get("peak").unwrap_or(slot.rms);
                    for (i, m) in slot.macros.iter_mut().enumerate() {
                        *m = get(&format!("macro{}", i + 1)).unwrap_or(0.0);
                    }
                }
            }
            slot.analysis_at = Some(at.checked_sub(Duration::from_secs_f64(age)).unwrap_or(at));
        }
        LinkSnapshot { state, at }
    }
}

/// The `audio.player` nodes that have a file.
pub fn players(graph: &Graph) -> Vec<NodeId> {
    graph.nodes().filter(|n| n.kind == "audio.player" && has_file(graph, n.id)).map(|n| n.id).collect()
}

/// Duration published by a loaded player (seconds).
pub fn player_duration(engine: &Engine, node: NodeId) -> Option<f64> {
    engine.channels(node).iter().find(|(k, v)| k == "duration" && *v > 0.0).map(|(_, v)| f64::from(*v))
}

/// Position in its file (seconds) of a player at project time `at`, for a render whose reference
/// instant is `t0`: at `t0` it is at `start + t0 * speed`, or, on a transport at `beats` quarter
/// notes, where its own `beats` channel says `beats`.
pub fn player_position(graph: &Graph, node: NodeId, beats: Option<f64>, t0: f64, at: f64, duration: f64) -> f64 {
    let speed = f64::from(number(graph, node, "speed", 1.0).max(0.0));
    let reference = match beats {
        Some(b) => {
            f64::from(number(graph, node, "offset", 0.0)) + b * 60.0 / f64::from(number(graph, node, "tempo", 120.0).max(1.0))
        }
        None => f64::from(number(graph, node, "start", 0.0)) + t0 * speed,
    };
    let position = reference + (at - t0) * speed;
    if boolean(graph, node, "loop", false) && duration > 0.0 { position.rem_euclid(duration) } else { position.max(0.0) }
}

/// Moves every loaded and playing player to its position at project time `at` (see
/// [`player_position`]). The players must have been evaluated at `at`, in offline mode.
pub fn seek_players(engine: &mut Engine, graph: &Graph, players: &[NodeId], beats: Option<f64>, t0: f64, at: f64) {
    for &p in players {
        if engine.error(p).is_some() || !boolean(graph, p, "playing", true) {
            continue;
        }
        let Some(duration) = player_duration(engine, p) else { continue };
        let _ = engine.command(p, "seek", player_position(graph, p, beats, t0, at, duration) as f32);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use projekt_graph::{Command, History};
    use projekt_mcp::SLOT_CHANNELS;

    /// Stereo 16-bit WAV: silence, then a 100 Hz sine of amplitude 0.8 between 1 s and 2 s, then
    /// silence until 3 s.
    pub(crate) fn write_stem(path: &Path) {
        let rate = 48_000u32;
        let data: Vec<u8> = (0..3 * rate)
            .flat_map(|i| {
                let t = i as f32 / rate as f32;
                let v = if (1.0..2.0).contains(&t) { 0.8 * (std::f32::consts::TAU * 100.0 * t).sin() } else { 0.0 };
                let s = ((v * 32767.0) as i16).to_le_bytes();
                [s[0], s[1], s[0], s[1]]
            })
            .collect();
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(rate.to_le_bytes());
        wav.extend((rate * 4).to_le_bytes());
        wav.extend(4u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        std::fs::write(path, wav).unwrap();
    }

    fn add(h: &mut History, kind: &str, params: &[(&str, ParamValue)]) -> NodeId {
        let add = Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None };
        let id = h.apply(add).unwrap().created.unwrap();
        for (name, value) in params {
            h.apply(Command::SetParam { node: id, param: (*name).into(), value: value.clone() }).unwrap();
        }
        id
    }

    #[test]
    fn slot_channels_match_the_analysis_channels() {
        assert_eq!(&SLOT_CHANNELS[..ANALYSIS], &CHANNEL_NAMES[..]);
        assert_eq!(usize::from(LINK_SLOTS), projekt_link::SLOTS);
    }

    /// A slot simulated by a stem: `audio.analysis` on that slot reads a non-zero level exactly
    /// while the stem sounds, and `ableton.level` its RMS and peak.
    #[test]
    fn stem_slot_gives_a_level_at_the_right_instants() {
        let folder = std::env::temp_dir().join(format!("projekt-stem-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        write_stem(&folder.join("lows.wav"));
        let slots = [LinkSlot { slot: 5, source: LinkSource::File("lows.wav".into()) }];
        let link = LinkSimulation::load(&slots, Some(&folder)).unwrap();
        let _ = std::fs::remove_dir_all(&folder);
        let at = Instant::now();
        let read = |t: f64| link.snapshot(TransportSnapshot::default(), t, at);
        for (t, sounding) in [(0.0, false), (0.5, false), (1.5, true), (1.9, true), (2.5, false), (10.0, false)] {
            let s = read(t);
            let analysis = s.analysis(5).expect("the slot always sends its analysis");
            let level = analysis[3];
            if sounding {
                // RMS of a sine of amplitude 0.8.
                assert!((level - 0.566).abs() < 0.08, "t={t}: level {level}");
                assert!(analysis[0] > 0.8, "t={t}: bass {analysis:?}");
                assert!((s.level_rms(5) - 0.566).abs() < 0.08 && s.level_peak(5) > 0.75, "t={t}");
            } else {
                assert!(level < 1e-3 && s.level_rms(5) < 1e-3, "t={t}: level {level}");
            }
            assert!(s.analysis(4).is_none());
        }

        let Ok(mut engine) = Engine::new_headless() else {
            eprintln!("engine part skipped: no GPU");
            return;
        };
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "audio.analysis", &[("source", ParamValue::Int(2)), ("slot", ParamValue::Int(5))]);
        for (t, sounding) in [(0.5, false), (1.5, true)] {
            engine.set_ableton(Some(read(t)));
            engine.evaluate(h.graph(), t as f32, &[n]).unwrap();
            assert_eq!(engine.error(n), None);
            let level = engine.channels(n).iter().find(|(k, _)| k == "level").unwrap().1;
            assert_eq!(level > 0.3, sounding, "t={t}: level {level}");
        }
    }

    #[test]
    fn values_slot_follows_its_keys() {
        let LinkSource::Values(v) = parse_values(&serde_json::json!({"level": [[1, 0], [3, 1]], "macro2": 0.25})).unwrap() else {
            panic!("values")
        };
        let link = LinkSimulation::load(&[LinkSlot { slot: 2, source: LinkSource::Values(v) }], None).unwrap();
        let s = link.snapshot(TransportSnapshot::default(), 2.0, Instant::now());
        assert_eq!(s.analysis(2).unwrap()[3], 0.5);
        assert_eq!((s.level_rms(2), s.macro_value(2, 2)), (0.5, 0.25));
        assert!(LinkSimulation::load(&[LinkSlot { slot: 1, source: LinkSource::File("/projekt/absent.wav".into()) }], None).is_err());
    }

    #[test]
    fn tempo_and_state_come_from_the_scene() {
        let mut h = History::new(Graph::new());
        add(&mut h, "channels.keyframes", &[("tempo", ParamValue::Float(183.0))]);
        add(&mut h, "texture.subtitles", &[("tempo", ParamValue::Float(120.0))]);
        assert_eq!(scene_tempo(h.graph()), Some(183.0));
        assert!(!has_state(h.graph()));
        add(&mut h, "channels.clock", &[("tempo", ParamValue::Float(90.0))]);
        assert_eq!(scene_tempo(h.graph()), None, "the nodes disagree");
        add(&mut h, "audio.player", &[("file", ParamValue::Text("a.wav".into())), ("tempo", ParamValue::Float(140.0))]);
        assert_eq!(scene_tempo(h.graph()), Some(140.0), "the player wins");
        add(&mut h, "texture.particles", &[]);
        assert!(has_state(h.graph()));
    }

    #[test]
    fn player_position_follows_start_speed_loop_and_beats() {
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "audio.player", &[("start", ParamValue::Float(1.0)), ("speed", ParamValue::Float(2.0)), ("loop", ParamValue::Bool(false))]);
        let b = add(&mut h, "audio.player", &[("tempo", ParamValue::Float(60.0)), ("offset", ParamValue::Float(0.5)), ("loop", ParamValue::Bool(true))]);
        assert_eq!(player_position(h.graph(), a, None, 3.0, 3.0, 100.0), 7.0);
        assert_eq!(player_position(h.graph(), a, None, 3.0, 2.0, 100.0), 5.0);
        // 4 quarter notes at 60 BPM, after an offset of 0.5 s.
        assert_eq!(player_position(h.graph(), b, Some(4.0), 2.0, 2.0, 100.0), 4.5);
        assert_eq!(player_position(h.graph(), b, Some(4.0), 2.0, 2.0, 3.0), 1.5);
    }
}
