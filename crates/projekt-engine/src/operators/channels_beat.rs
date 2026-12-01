//! `channels.beat`: tempo and beat position without Ableton.
//!
//! Events come from a `tap` button (source 0) or from rising crossings of `threshold` on
//! `channel` of the input (source 1: taps on a channel, or attacks such as `bass_attack` of
//! `audio.analysis`, which gives the tempo by detection). The tempo is the median of the last
//! intervals between events, folded into 60 to 200 BPM (a double or half tempo is brought back
//! into this range). Until the first measure, the tempo is the `bpm` parameter.
//!
//! Each accepted event puts the beat position on the nearest beat. The position advances with
//! the time (the integral of the tempo), never with the number of evaluations.
//! Outputs: `bpm` (quarter notes per minute), `beat` (position in beats of the signature),
//! `bar` (position in bars), `pulse` (1 on the beat, decaying over `release`), `phase` (position
//! within the beat, 0 to 1).

use crate::{Context, OpResult, Operator, operator};

/// Number of intervals kept for the median.
const HISTORY: usize = 8;
/// Intervals shorter than this are bounces: the event is ignored.
const MIN_INTERVAL: f32 = 0.05;
/// A longer gap starts a new measure: the intervals are forgotten.
const MAX_INTERVAL: f32 = 2.0;
const MIN_BPM: f32 = 60.0;
const MAX_BPM: f32 = 200.0;

#[derive(Default)]
struct Beat {
    time: Option<f32>,
    /// Position in beats of the signature, from the first evaluation.
    position: f64,
    /// Tempo measured from the events, in quarter notes per minute.
    tempo: Option<f32>,
    intervals: Vec<f32>,
    last_event: Option<f32>,
    previous_button: bool,
    previous_value: Option<f32>,
}

/// Tempo (quarter notes per minute) from the intervals (seconds) between beats of the signature.
fn tempo(intervals: &[f32], denominator: f32) -> f32 {
    let mut sorted = intervals.to_vec();
    sorted.sort_by(f32::total_cmp);
    let n = sorted.len();
    let median = if n % 2 == 1 { sorted[n / 2] } else { 0.5 * (sorted[n / 2 - 1] + sorted[n / 2]) };
    let mut bpm = 240.0 / (denominator * median);
    while bpm < MIN_BPM {
        bpm *= 2.0;
    }
    while bpm > MAX_BPM {
        bpm /= 2.0;
    }
    bpm
}

impl Beat {
    fn event(&mut self, t: f32, denominator: f32) {
        if let Some(last) = self.last_event {
            let interval = t - last;
            if interval < MIN_INTERVAL {
                return;
            }
            if interval > MAX_INTERVAL {
                self.intervals.clear();
            } else {
                self.intervals.push(interval);
                if self.intervals.len() > HISTORY {
                    self.intervals.remove(0);
                }
                self.tempo = Some(tempo(&self.intervals, denominator));
            }
        }
        self.last_event = Some(t);
        self.position = self.position.round();
    }
}

impl Operator for Beat {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        let t = ctx.time;
        if self.time.is_none_or(|prev| t < prev) {
            *self = Beat::default();
        }
        let denominator = p.int("denominator").max(1) as f32;
        let numerator = p.int("numerator").max(1) as f32;

        let button = p.bool("tap");
        let button_event = button && !self.previous_button;
        self.previous_button = button;
        let mut channel_event = false;
        if ctx.input("input").is_some() {
            let channel = p.text("channel");
            let value = ctx
                .channel("input", &channel)
                .ok_or_else(|| projekt_i18n::t!("engine.channels.beat.channel_missing", channel = channel))?;
            let threshold = p.float("threshold");
            channel_event = self.previous_value.is_some_and(|prev| prev < threshold) && value >= threshold;
            self.previous_value = Some(value);
        }
        let event = if p.int("source") == 0 { button_event } else { channel_event };

        // The position advances at the tempo in force until now.
        let bpm = self.tempo.unwrap_or(p.float("bpm")).max(1.0);
        if let Some(prev) = self.time {
            self.position += f64::from(t - prev) * f64::from(bpm) / 60.0 * f64::from(denominator) / 4.0;
        }
        self.time = Some(t);
        if event {
            self.event(t, denominator);
        }

        let bpm = self.tempo.unwrap_or(p.float("bpm")).max(1.0);
        let phase = self.position.rem_euclid(1.0) as f32;
        let beat_duration = 60.0 / bpm * 4.0 / denominator;
        let release = p.float("release").max(0.0);
        let pulse = if release > 0.0 { (1.0 - phase * beat_duration / release).clamp(0.0, 1.0) } else { 0.0 };
        let beat = self.position as f32;
        Ok(OpResult::Channels(vec![
            ("bpm".to_string(), bpm),
            ("beat".to_string(), beat),
            ("bar".to_string(), beat / numerator),
            ("pulse".to_string(), pulse),
            ("phase".to_string(), phase),
        ]))
    }
}

operator!("channels.beat", Beat);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn assert_approx_eq(a: f32, b: f32, tolerance: f32) {
        assert!((a - b).abs() < tolerance, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    /// Button press at `t` (pressed then released 10 ms later, both evaluated).
    fn tap(e: &mut crate::Engine, g: &mut History, b: NodeId, t: f32) {
        param(g, b, "tap", ParamValue::Bool(true));
        e.evaluate(g.graph(), t, &[b]).unwrap();
        param(g, b, "tap", ParamValue::Bool(false));
        e.evaluate(g.graph(), t + 0.01, &[b]).unwrap();
    }

    fn set_x(e: &mut crate::Engine, g: &mut History, c: NodeId, b: NodeId, x: f32, t: f32) {
        param(g, c, "channels", ParamValue::Text(format!("x = {x}")));
        e.evaluate(g.graph(), t, &[b]).unwrap();
    }

    /// Attacks of the channel `x` every `interval` seconds, from 1 s, with an extra sample
    /// between two attacks (the times are not those of a regular frame rate).
    fn attacks(e: &mut crate::Engine, g: &mut History, c: NodeId, b: NodeId, interval: f32, count: usize) {
        let mut t = 1.0;
        for _ in 0..count {
            set_x(e, g, c, b, 0.0, t - 0.02);
            set_x(e, g, c, b, 1.0, t);
            set_x(e, g, c, b, 0.0, t + interval * 0.5);
            t += interval;
        }
    }

    fn detection_node(g: &mut History) -> (NodeId, NodeId) {
        let c = add_node(g, "channels.constant");
        param(g, c, "channels", ParamValue::Text("x = 0".into()));
        let b = add_node(g, "channels.beat");
        // Source 1: events from the rising crossings of channel `x`.
        crate::tests::int(g, b, "source", 1);
        param(g, b, "channel", ParamValue::Text("x".into()));
        param(g, b, "threshold", ParamValue::Float(0.5));
        link(g, c, b, "input");
        (c, b)
    }

    #[test]
    fn tap_tempo_120_phase_pulse_and_bar() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let b = add_node(&mut g, "channels.beat");
        param(&mut g, b, "release", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 0.0, &[b]).unwrap();
        // Four taps at irregular evaluation times: 0.5 s between taps is 120 quarter notes per minute.
        for t in [0.0, 0.5, 1.0, 1.5] {
            tap(&mut e, &mut g, b, t);
        }
        assert_approx_eq(channel(&e, b, "bpm"), 120.0, 1e-3);
        // Halfway between two beats (1.5 s and 2.0 s): position 3.5 beats, phase 0.5.
        e.evaluate(g.graph(), 1.75, &[b]).unwrap();
        assert_approx_eq(channel(&e, b, "beat"), 3.5, 1e-3);
        assert_approx_eq(channel(&e, b, "phase"), 0.5, 1e-3);
        assert_approx_eq(channel(&e, b, "bar"), 0.875, 1e-3);
        // 0.25 s after the beat (beat lasts 0.5 s), release 0.5 s: pulse 0.5.
        assert_approx_eq(channel(&e, b, "pulse"), 0.5, 1e-3);
    }

    #[test]
    fn three_four_signature_bar_count() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let b = add_node(&mut g, "channels.beat");
        crate::tests::int(&mut g, b, "numerator", 3);
        for t in [0.0, 0.5, 1.0, 1.5] {
            tap(&mut e, &mut g, b, t);
        }
        // Position 5 beats at 2.5 s (2 beats per second): bar 5 / 3.
        e.evaluate(g.graph(), 2.5, &[b]).unwrap();
        assert_approx_eq(channel(&e, b, "beat"), 5.0, 1e-2);
        assert_approx_eq(channel(&e, b, "bar"), 5.0 / 3.0, 1e-2);
    }

    #[test]
    fn tap_tempo_174() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let b = add_node(&mut g, "channels.beat");
        let interval = 60.0 / 174.0;
        for k in 0..6 {
            tap(&mut e, &mut g, b, k as f32 * interval);
        }
        assert_approx_eq(channel(&e, b, "bpm"), 174.0, 0.05);
    }

    #[test]
    fn detects_120_bpm_from_attacks() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, b) = detection_node(&mut g);
        // The fallback tempo is different: the detection must replace it.
        param(&mut g, b, "bpm", ParamValue::Float(100.0));
        attacks(&mut e, &mut g, c, b, 0.5, 9);
        assert_approx_eq(channel(&e, b, "bpm"), 120.0, 1e-2);
    }

    #[test]
    fn detects_174_bpm_from_attacks() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (c, b) = detection_node(&mut g);
        param(&mut g, b, "bpm", ParamValue::Float(100.0));
        attacks(&mut e, &mut g, c, b, 60.0 / 174.0, 9);
        assert_approx_eq(channel(&e, b, "bpm"), 174.0, 0.05);
    }

    #[test]
    fn fallback_tempo_before_any_event() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let b = add_node(&mut g, "channels.beat");
        param(&mut g, b, "bpm", ParamValue::Float(90.0));
        e.evaluate(g.graph(), 0.0, &[b]).unwrap();
        e.evaluate(g.graph(), 1.0, &[b]).unwrap();
        assert_approx_eq(channel(&e, b, "bpm"), 90.0, 1e-3);
        // 1.5 beats at 90 BPM in 4/4: one second is 1.5 beats.
        assert_approx_eq(channel(&e, b, "beat"), 1.5, 1e-3);
    }

    #[test]
    fn missing_channel_reported() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let (_, b) = detection_node(&mut g);
        param(&mut g, b, "channel", ParamValue::Text("absent".into()));
        e.evaluate(g.graph(), 0.0, &[b]).unwrap();
        assert!(e.error(b).unwrap().contains("absent"));
    }
}
