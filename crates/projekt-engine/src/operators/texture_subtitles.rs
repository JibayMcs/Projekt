//! `texture.subtitles`: synchronized phrases read from an .srt or .lrc file, drawn with the text
//! rendering of `texture.text` (`output`), and published as channels (`events`).
//!
//! Position in the file: project time, Ableton's transport (beats converted with Ableton's tempo,
//! or the `tempo` parameter when there is none) or a channel of the input (`position` of
//! `audio.player`...), with `offset` added. The result is a function of that position only, never of the frame rate. The file is
//! read again when its modification time or size changes.

use std::path::PathBuf;
use std::time::SystemTime;

use crate::subtitles::{Cue, Format, parse};
use super::texture_text::TextPainter;
use crate::files::resolve_path;
use crate::{Context, OpResult, Operator, Params, operator};

#[derive(Default)]
struct Subtitles {
    painter: TextPainter,
    /// What the loaded cues were read with: file, fingerprint, and LRC `max_duration`.
    loaded: Option<(Source, Vec<Cue>)>,
    /// Current phrase, for `info()`.
    current: Option<String>,
}

#[derive(Clone, PartialEq)]
struct Source {
    path: PathBuf,
    print: Option<(SystemTime, u64)>,
    max_duration: u32,
}

/// Phrase on screen at a time, and the values of the `events` channels.
#[derive(Clone, Debug, PartialEq)]
struct Moment {
    /// Index of the current phrase.
    line: Option<usize>,
    trigger: bool,
    progress: f32,
    age: f32,
}

/// Index of the phrase shown at `t`: among those that started and have not ended, the one that
/// started last.
fn current_line(cues: &[Cue], t: f64) -> Option<usize> {
    let started = cues.partition_point(|c| c.start <= t);
    (0..started).rev().find(|&i| t < cues[i].end)
}

fn moment(cues: &[Cue], t: f64, pulse: f64) -> Moment {
    let line = current_line(cues, t);
    // Pulse: from the start of the last phrase that started, even if it is already over.
    let started = cues.partition_point(|c| c.start <= t);
    let trigger = started > 0 && t - cues[started - 1].start < pulse;
    match line {
        Some(i) => {
            let c = &cues[i];
            Moment {
                line,
                trigger,
                progress: ((t - c.start) / (c.end - c.start)).clamp(0.0, 1.0) as f32,
                age: (t - c.start) as f32,
            }
        }
        None => Moment { line: None, trigger, progress: 0.0, age: 0.0 },
    }
}

/// Opacity of the phrase `cue` at `t`: fades in and out over `fade` seconds (less if the phrase
/// is shorter than twice that).
fn opacity(cue: &Cue, t: f64, fade: f64) -> f32 {
    if fade <= 0.0 {
        return 1.0;
    }
    (((t - cue.start) / fade).min((cue.end - t) / fade)).clamp(0.0, 1.0) as f32
}

fn channels(cues: &[Cue], m: &Moment, t: f64) -> Vec<(String, f32)> {
    let duration = m.line.map_or(0.0, |i| (cues[i].end - cues[i].start) as f32);
    vec![
        ("line".to_string(), m.line.map_or(-1.0, |i| i as f32)),
        ("trigger".to_string(), if m.trigger { 1.0 } else { 0.0 }),
        ("progress".to_string(), m.progress),
        ("age".to_string(), m.age),
        ("active".to_string(), if m.line.is_some() { 1.0 } else { 0.0 }),
        ("count".to_string(), cues.len() as f32),
        ("time".to_string(), t as f32),
        ("duration".to_string(), duration),
    ]
}

/// Modification time and size of the file, if it can be read; checked on disk at most once per
/// [`crate::files::STAMP_INTERVAL`] (the node is evaluated on every frame).
fn fingerprint(path: &std::path::Path) -> Option<(SystemTime, u64)> {
    crate::files::stamp(path)
}

impl Subtitles {
    /// The phrases of the file, read again when it changed. A missing or invalid file is an error.
    fn cues(&mut self, ctx: &Context<'_>) -> Result<&[Cue], String> {
        let file = ctx.params.text("file");
        if file.trim().is_empty() {
            self.loaded = None;
            return Ok(&[]);
        }
        let path = resolve_path(&file, ctx.project_folder);
        let print = fingerprint(&path);
        let max_duration = ctx.params.float("max_duration");
        let source = Source { path: path.clone(), print, max_duration: max_duration.to_bits() };
        if self.loaded.as_ref().is_none_or(|(s, _)| *s != source) {
            self.loaded = None;
            let bytes = std::fs::read(&path)
                .map_err(|e| projekt_i18n::t!("engine.subtitles.unreadable", path = path.display(), e = e))?;
            let content = String::from_utf8_lossy(&bytes);
            let cues = parse(&content, Format::detect(&file, &content), f64::from(max_duration))
                .map_err(|e| projekt_i18n::t!("engine.subtitles.invalid", path = path.display(), e = e))?;
            self.loaded = Some((source, cues));
        }
        Ok(&self.loaded.as_ref().expect("loaded above").1)
    }
}

/// Position in the file, in seconds, before `offset`.
fn position(ctx: &Context<'_>) -> Result<f64, String> {
    let p = &ctx.params;
    let tempo = f64::from(p.float("tempo"));
    let beats = |b: f64| b * 60.0 / tempo.max(1.0);
    match p.int("source") {
        0 => Ok(f64::from(ctx.time)),
        1 => Ok(match ctx.ableton {
            Some(s) => {
                let bpm = f64::from(s.transport().bpm);
                s.position() * 60.0 / if bpm >= 1.0 { bpm } else { tempo.max(1.0) }
            }
            None => 0.0,
        }),
        _ => {
            let channel = p.text("channel");
            if ctx.input("input").is_none() {
                return Err(projekt_i18n::t!("engine.subtitles.no_input"));
            }
            let v = f64::from(
                ctx.channel("input", &channel)
                    .ok_or_else(|| projekt_i18n::t!("engine.subtitles.channel_missing", channel = channel))?,
            );
            Ok(if p.int("unit") == 1 { beats(v) } else { v })
        }
    }
}

impl Operator for Subtitles {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.int("source") != 2
    }

    /// Fingerprint (size, modification time) of the file: a save from the editor or the MCP tool
    /// redraws the node even when nothing else changed (paused time, `channel` source).
    fn external_signature(&self, params: &Params<'_>, project_folder: Option<&std::path::Path>) -> u64 {
        use std::hash::{Hash, Hasher};
        let file = params.text("file");
        if file.trim().is_empty() {
            return 0;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        fingerprint(&resolve_path(&file, project_folder)).hash(&mut h);
        h.finish()
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let t = position(ctx)? + f64::from(ctx.params.float("offset"));
        let (pulse, fade, upper) =
            (f64::from(ctx.params.float("pulse")), f64::from(ctx.params.float("fade")), ctx.params.int("transform_case") == 1);
        if let Err(e) = self.cues(ctx) {
            // No stale phrase stays on screen while the file is missing or invalid.
            self.current = None;
            if let Some(out) = ctx.output {
                ctx.clear(&out.view, [0.0; 4]);
            }
            return Err(e);
        }
        // Disjoint fields: the cues stay borrowed while the painter draws.
        let cues = self.loaded.as_ref().map_or(&[][..], |(_, c)| c.as_slice());
        let m = moment(cues, t, pulse);
        let (text, alpha) = match m.line {
            Some(i) if upper => (cues[i].text.to_uppercase(), opacity(&cues[i], t, fade)),
            Some(i) => (cues[i].text.clone(), opacity(&cues[i], t, fade)),
            None => (String::new(), 1.0),
        };
        self.current = m.line.map(|_| text.clone());
        self.painter.paint(ctx, &text, alpha)?;
        Ok(OpResult::ChannelsAndImage(channels(cues, &m, t)))
    }

    /// Current phrase, shown on the node and in `describe_node`.
    fn info(&self) -> Option<String> {
        self.current.clone()
    }
}

operator!("texture.subtitles", Subtitles);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn cue(start: f64, end: f64, text: &str) -> Cue {
        Cue { start, end, text: text.into() }
    }

    fn sample() -> Vec<Cue> {
        vec![cue(2.0, 4.0, "un"), cue(5.0, 6.0, "deux"), cue(6.0, 8.0, "trois")]
    }

    #[test]
    fn moments_before_during_between_and_after() {
        let cues = sample();
        // Before the first phrase.
        let m = moment(&cues, 1.0, 0.1);
        assert_eq!((m.line, m.trigger, m.progress, m.age), (None, false, 0.0, 0.0));
        // At the start: trigger, age 0.
        let m = moment(&cues, 2.0, 0.1);
        assert_eq!((m.line, m.trigger, m.progress), (Some(0), true, 0.0));
        // During, after the pulse.
        let m = moment(&cues, 3.0, 0.1);
        assert_eq!((m.line, m.trigger), (Some(0), false));
        assert!((m.progress - 0.5).abs() < 1e-6 && (m.age - 1.0).abs() < 1e-6);
        // Between two phrases.
        let m = moment(&cues, 4.5, 0.1);
        assert_eq!((m.line, m.trigger), (None, false));
        // Phrases that follow each other: the second takes over at its start.
        let m = moment(&cues, 6.0, 0.1);
        assert_eq!((m.line, m.trigger), (Some(2), true));
        // After the last one.
        let m = moment(&cues, 8.0, 0.1);
        assert_eq!((m.line, m.trigger), (None, false));
        let m = moment(&cues, 100.0, 0.1);
        assert_eq!(m.line, None);
        // Nothing at all.
        assert_eq!(moment(&[], 3.0, 0.1).line, None);
    }

    #[test]
    fn overlapping_phrases_show_the_latest_started() {
        let cues = vec![cue(0.0, 10.0, "long"), cue(2.0, 3.0, "court")];
        assert_eq!(current_line(&cues, 1.0), Some(0));
        assert_eq!(current_line(&cues, 2.5), Some(1));
        assert_eq!(current_line(&cues, 5.0), Some(0));
    }

    #[test]
    fn fade_in_and_out() {
        let c = cue(10.0, 14.0, "x");
        assert_eq!(opacity(&c, 11.0, 0.0), 1.0);
        assert!((opacity(&c, 10.25, 0.5) - 0.5).abs() < 1e-6);
        assert_eq!(opacity(&c, 12.0, 0.5), 1.0);
        assert!((opacity(&c, 13.75, 0.5) - 0.5).abs() < 1e-6);
    }

    fn value(e: &crate::Engine, n: projekt_graph::NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap_or_else(|| panic!("no channel {name}")).1
    }

    fn temp_file(name: &str, content: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("projekt-subtitles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn operator_publishes_line_trigger_progress_and_active() {
        let Some(mut e) = engine() else { return };
        let path = temp_file(
            "ops.srt",
            "1\r\n00:00:02,000 --> 00:00:04,000\r\nBonjour\r\n\r\n2\r\n00:00:05,000 --> 00:00:06,000\r\nÀ bientôt\r\n",
        );
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.subtitles");
        param(&mut g, n, "file", ParamValue::Text(path.display().to_string()));
        param(&mut g, n, "size", ParamValue::Float(0.3));
        param(&mut g, n, "position", ParamValue::Vec2([0.5, 0.5]));
        let at = |e: &mut crate::Engine, g: &History, t: f32| {
            e.evaluate(g.graph(), t, &[n]).unwrap();
            assert_eq!(e.error(n), None);
        };
        at(&mut e, &g, 1.0);
        assert_eq!(value(&e, n, "line"), -1.0);
        assert_eq!(value(&e, n, "active"), 0.0);
        assert_eq!(value(&e, n, "trigger"), 0.0);
        assert_eq!(value(&e, n, "count"), 2.0);
        assert!(e.read_rgba8(n).unwrap().pixels().all(|p| p.0[3] == 0));
        at(&mut e, &g, 2.05);
        assert_eq!(value(&e, n, "line"), 0.0);
        assert_eq!(value(&e, n, "trigger"), 1.0);
        assert_eq!(value(&e, n, "active"), 1.0);
        assert!(e.read_rgba8(n).unwrap().pixels().any(|p| p.0[3] > 200));
        assert_eq!(e.info(n), Some("Bonjour"));
        at(&mut e, &g, 3.0);
        assert_eq!(value(&e, n, "trigger"), 0.0);
        assert!((value(&e, n, "progress") - 0.5).abs() < 1e-3);
        assert!((value(&e, n, "age") - 1.0).abs() < 1e-3);
        at(&mut e, &g, 4.5);
        assert_eq!((value(&e, n, "line"), value(&e, n, "active")), (-1.0, 0.0));
        assert!(e.read_rgba8(n).unwrap().pixels().all(|p| p.0[3] == 0));
        at(&mut e, &g, 5.5);
        assert_eq!(value(&e, n, "line"), 1.0);
        at(&mut e, &g, 9.0);
        assert_eq!((value(&e, n, "line"), value(&e, n, "active")), (-1.0, 0.0));
        // Offset shifts the phrases: the first now starts at 12 s.
        param(&mut g, n, "offset", ParamValue::Float(-10.0));
        at(&mut e, &g, 12.5);
        assert_eq!(value(&e, n, "line"), 0.0);
    }

    #[test]
    fn a_rewritten_file_is_shown_without_any_other_change() {
        let Some(mut e) = engine() else { return };
        let path = temp_file("rewrite.srt", "1\n00:00:01,000 --> 00:00:05,000\nAvant\n");
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.subtitles");
        param(&mut g, n, "file", ParamValue::Text(path.display().to_string()));
        // Channel source without input change, and the same time: only the file changes.
        for source in [0, 2] {
            param(&mut g, n, "source", ParamValue::Int(source));
            if source == 2 {
                let lfo = add_node(&mut g, "value.lfo");
                param(&mut g, lfo, "amplitude", ParamValue::Float(0.0));
                link(&mut g, lfo, n, "input");
                param(&mut g, n, "channel", ParamValue::Text("value".into()));
                std::fs::write(&path, "1\n00:00:00,000 --> 00:00:05,000\nAvant\n").unwrap();
                crate::files::expire_stamp(&path);
            }
            e.evaluate(g.graph(), 2.0, &[n]).unwrap();
            assert_eq!(e.error(n), None);
            assert_eq!(e.info(n), Some("Avant"));
            let text = if source == 0 { "Après coup" } else { "Ensuite, encore" };
            std::fs::write(&path, format!("1\n00:00:00,000 --> 00:00:05,000\n{text}\n")).unwrap();
            crate::files::expire_stamp(&path);
            e.evaluate(g.graph(), 2.0, &[n]).unwrap();
            assert_eq!(e.info(n), Some(text));
        }
    }

    #[test]
    fn missing_or_invalid_file_is_a_node_error() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "texture.subtitles");
        let good = temp_file("good.srt", "1\n00:00:00,000 --> 00:00:05,000\nVisible\n");
        param(&mut g, n, "file", ParamValue::Text(good.display().to_string()));
        param(&mut g, n, "size", ParamValue::Float(0.3));
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        assert!(e.read_rgba8(n).unwrap().pixels().any(|p| p.0[3] > 200));
        // The error clears the output: the last phrase does not stay on screen.
        param(&mut g, n, "file", ParamValue::Text("/nonexistent/paroles.srt".into()));
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
        assert!(e.read_rgba8(n).unwrap().pixels().all(|p| p.0[3] == 0));
        assert_eq!(e.info(n), None);
        let path = temp_file("bad.srt", "1\n00:00:xx --> 00:00:03,000\ntexte\n");
        param(&mut g, n, "file", ParamValue::Text(path.display().to_string()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
        param(&mut g, n, "file", ParamValue::Text(String::new()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
    }
}
