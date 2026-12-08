//! `channels.timer`: counts a duration, or a list of segments (`segments`, durations in seconds
//! separated by spaces, which then replaces `duration`).
//!
//! `start` runs the timer (from zero again if it had finished), `stop` pauses it, `reset` stops
//! it and goes back to zero. Each acts on the rising edge of its button, or on a rising crossing
//! of `threshold` by its channel of the optional input. In the same evaluation, `reset` is
//! applied first, then `stop`, then `start`. With `autostart`, the timer runs from its first
//! evaluation. Time is the sum of the `dt` steps, never a number of frames; when time goes
//! backwards the node starts over.
//!
//! Outputs: `progress` (0 to 1), `time` (seconds in the current pass), `done` (1 once finished,
//! always 0 when looping), `loops` (completed passes), `segment` (index from 0) and
//! `segment_progress` (0 to 1).

use crate::{Context, OpResult, Operator, Params, operator};

/// Tolerance on the end of a pass: sums of frame steps do not land exactly on the duration.
const EPSILON: f64 = 1e-4;
/// Shortest segment, in seconds (as the shortest `duration`).
const MIN_SEGMENT: f64 = 0.001;

/// Rising edge detector of a button and of a channel.
#[derive(Default)]
struct Command {
    button: bool,
    value: Option<f32>,
}

impl Command {
    fn fired(&mut self, button: bool, value: Option<f32>, threshold: f32) -> bool {
        let pressed = button && !self.button;
        let crossed = value.is_some_and(|v| v >= threshold && self.value.is_some_and(|prev| prev < threshold));
        self.button = button;
        self.value = value;
        pressed || crossed
    }
}

#[derive(Default)]
struct Timer {
    time: Option<f32>,
    running: bool,
    /// Seconds elapsed in the current pass.
    elapsed: f64,
    loops: u64,
    done: bool,
    start: Command,
    stop: Command,
    reset: Command,
}

/// Durations of the segments: the written list, or the single `duration`.
fn segments(p: &Params<'_>) -> Result<Vec<f64>, String> {
    let text = p.text("segments");
    let mut list = Vec::new();
    for piece in text.split(|c: char| c.is_whitespace() || c == ';' || c == ',').filter(|s| !s.is_empty()) {
        match piece.parse::<f64>() {
            Ok(v) if v.is_finite() && v >= MIN_SEGMENT => list.push(v),
            _ => return Err(projekt_i18n::t!("engine.channels.timer.bad_segment", piece = piece)),
        }
    }
    if list.is_empty() {
        list.push(f64::from(p.float("duration")).max(MIN_SEGMENT));
    }
    Ok(list)
}

/// Index of the segment containing `time`, and the progress inside it.
fn segment_at(list: &[f64], time: f64) -> (usize, f64) {
    let mut start = 0.0;
    for (i, length) in list.iter().enumerate() {
        if time < start + length - EPSILON || i + 1 == list.len() {
            return (i, ((time - start) / length).clamp(0.0, 1.0));
        }
        start += length;
    }
    (0, 0.0)
}

/// Values of the `start`, `stop` and `reset` channels of the input.
fn command_channels(ctx: &Context<'_>) -> Result<[Option<f32>; 3], String> {
    if ctx.input("input").is_none() {
        return Ok([None; 3]);
    }
    let names = ["start_channel", "stop_channel", "reset_channel"].map(|id| ctx.params.text(id));
    let values = [0, 1, 2].map(|i| ctx.channel("input", &names[i]));
    // A command may be left unused, but an input giving none of them is a naming mistake.
    if values.iter().all(Option::is_none) {
        let channels = names.join(", ");
        return Err(projekt_i18n::t!("engine.channels.timer.no_command_channel", channels = channels));
    }
    Ok(values)
}

impl Operator for Timer {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let p = ctx.params;
        if self.time.is_none_or(|prev| ctx.time < prev) {
            *self = Timer { running: p.bool("autostart"), ..Timer::default() };
        } else if self.running {
            self.elapsed += f64::from(ctx.dt);
        }
        self.time = Some(ctx.time);

        let list = segments(&p)?;
        let total: f64 = list.iter().sum();
        let looping = p.bool("loop");

        // The time run since the last evaluation is settled before the commands of this one.
        if looping {
            self.done = false;
            if self.elapsed >= total - EPSILON {
                let passes = ((self.elapsed + EPSILON) / total).floor().max(1.0);
                self.elapsed = (self.elapsed - passes * total).max(0.0);
                self.loops += passes as u64;
            }
        } else if self.elapsed >= total - EPSILON {
            self.elapsed = total;
            if !self.done {
                self.done = true;
                self.running = false;
                self.loops += 1;
            }
        } else {
            self.done = false;
        }

        let [start_value, stop_value, reset_value] = command_channels(ctx)?;
        let threshold = p.float("threshold");
        if self.reset.fired(p.bool("reset"), reset_value, threshold) {
            self.running = false;
            self.elapsed = 0.0;
            self.loops = 0;
            self.done = false;
        }
        if self.stop.fired(p.bool("stop"), stop_value, threshold) {
            self.running = false;
        }
        if self.start.fired(p.bool("start"), start_value, threshold) {
            if self.done {
                self.elapsed = 0.0;
                self.done = false;
            }
            self.running = true;
        }

        let (segment, segment_progress) = segment_at(&list, self.elapsed);
        Ok(OpResult::Channels(vec![
            ("progress".to_string(), (self.elapsed / total).clamp(0.0, 1.0) as f32),
            ("time".to_string(), self.elapsed as f32),
            ("done".to_string(), if self.done { 1.0 } else { 0.0 }),
            ("loops".to_string(), self.loops as f32),
            ("segment".to_string(), segment as f32),
            ("segment_progress".to_string(), segment_progress as f32),
        ]))
    }
}

operator!("channels.timer", Timer);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn assert_approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> f32 {
        e.channels(n).iter().find(|(k, _)| k == name).unwrap().1
    }

    fn timer(g: &mut History, duration: f32) -> NodeId {
        let n = add_node(g, "channels.timer");
        param(g, n, "duration", ParamValue::Float(duration));
        n
    }

    /// Evaluates every 0.25 s after `from` up to `to`.
    fn run(e: &mut crate::Engine, g: &History, n: NodeId, from: f32, to: f32) {
        let steps = ((to - from) / 0.25).round() as u32;
        for i in 1..=steps {
            e.evaluate(g.graph(), from + i as f32 * 0.25, &[n]).unwrap();
        }
    }

    #[test]
    fn buttons_start_pause_and_reset() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = timer(&mut g, 4.0);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        run(&mut e, &g, n, 0.0, 1.0);
        assert_approx_eq(channel(&e, n, "time"), 0.0);
        param(&mut g, n, "start", ParamValue::Bool(true));
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        run(&mut e, &g, n, 1.0, 2.0);
        assert_approx_eq(channel(&e, n, "time"), 1.0);
        assert_approx_eq(channel(&e, n, "progress"), 0.25);
        param(&mut g, n, "stop", ParamValue::Bool(true));
        e.evaluate(g.graph(), 2.0, &[n]).unwrap();
        run(&mut e, &g, n, 2.0, 3.0);
        assert_approx_eq(channel(&e, n, "time"), 1.0);
        param(&mut g, n, "reset", ParamValue::Bool(true));
        e.evaluate(g.graph(), 3.0, &[n]).unwrap();
        assert_approx_eq(channel(&e, n, "time"), 0.0);
    }

    #[test]
    fn finishes_then_restarts_on_a_start_channel() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = timer(&mut g, 1.0);
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("start = 0".into()));
        link(&mut g, c, n, "input");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("start = 1".into()));
        e.evaluate(g.graph(), 0.25, &[n]).unwrap();
        run(&mut e, &g, n, 0.25, 2.0);
        assert_eq!(channel(&e, n, "done"), 1.0);
        assert_eq!(channel(&e, n, "loops"), 1.0);
        assert_eq!(channel(&e, n, "progress"), 1.0);
        param(&mut g, c, "channels", ParamValue::Text("start = 0".into()));
        e.evaluate(g.graph(), 2.25, &[n]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("start = 1".into()));
        e.evaluate(g.graph(), 2.5, &[n]).unwrap();
        assert_eq!(channel(&e, n, "done"), 0.0);
        assert_approx_eq(channel(&e, n, "time"), 0.0);
    }

    #[test]
    fn loops_and_segments() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = timer(&mut g, 10.0);
        param(&mut g, n, "segments", ParamValue::Text("1 2".into()));
        param(&mut g, n, "loop", ParamValue::Bool(true));
        param(&mut g, n, "autostart", ParamValue::Bool(true));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        run(&mut e, &g, n, 0.0, 2.0);
        assert_eq!(channel(&e, n, "segment"), 1.0);
        assert_approx_eq(channel(&e, n, "segment_progress"), 0.5);
        run(&mut e, &g, n, 2.0, 7.5);
        // 7.5 s over passes of 3 s: two completed, 1.5 s into the third.
        assert_eq!(channel(&e, n, "loops"), 2.0);
        assert_approx_eq(channel(&e, n, "time"), 1.5);
        assert_eq!(channel(&e, n, "done"), 0.0);
    }

    #[test]
    fn same_result_at_30_60_and_144_frames_per_second() {
        let Some(mut e) = engine() else { return };
        for frame_rate in [30u32, 60, 144] {
            let mut g = History::new(Graph::new());
            let n = timer(&mut g, 0.75);
            param(&mut g, n, "loop", ParamValue::Bool(true));
            param(&mut g, n, "autostart", ParamValue::Bool(true));
            for i in 0..=2 * frame_rate {
                e.evaluate(g.graph(), i as f32 / frame_rate as f32, &[n]).unwrap();
            }
            assert_eq!(channel(&e, n, "loops"), 2.0, "{frame_rate} fps");
            assert_approx_eq(channel(&e, n, "time"), 0.5);
        }
    }

    #[test]
    fn bad_segments_and_missing_channels_reported() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = timer(&mut g, 1.0);
        param(&mut g, n, "segments", ParamValue::Text("1 abc".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).unwrap().contains("abc"));
        param(&mut g, n, "segments", ParamValue::Text(String::new()));
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("other = 0".into()));
        link(&mut g, c, n, "input");
        e.evaluate(g.graph(), 0.1, &[n]).unwrap();
        assert!(e.error(n).unwrap().contains("start"));
    }
}
