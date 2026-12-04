//! Pure mapping of channel values to MIDI messages: range and curve, deadband, rate limit,
//! note state machine and the solo helper for the MIDI mapping mode of a DAW.
//!
//! Nothing here opens a port or reads a clock: the caller gives the current instant and sends
//! the returned [`Message`]s itself. Used by `channels.midi_out`, and meant to be reused by
//! other nodes that drive a DAW.
//!
//! Every note that was started is remembered with the channel and number it was started on, so
//! it is released even when its mapping changes, is disabled, loses its source or disappears:
//! call [`MidiMapper::panic`] before closing the port.

use std::time::{Duration, Instant};

/// Controller number of the "All Notes Off" channel mode message.
pub const ALL_NOTES_OFF: u8 = 123;
/// A note mapping starts a note when its shaped value reaches this level.
pub const NOTE_THRESHOLD: f32 = 0.5;
/// Delay between two steps of the solo wiggle.
pub const WIGGLE_STEP: Duration = Duration::from_millis(100);
/// Positions (0..1) a continuous mapping goes through when it is selected with solo.
pub const WIGGLE: [f32; 5] = [0.25, 0.75, 0.25, 0.75, 0.5];
/// Steps during which the note of the solo wiggle is held.
const WIGGLE_NOTE_STEPS: usize = 2;

/// What a mapping sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MessageType {
    /// 7-bit control change.
    #[default]
    Control7,
    /// 14-bit control change: MSB on the controller (0..31), LSB on the controller + 32.
    Control14,
    /// A note of fixed length each time the value rises over the threshold.
    NoteTrigger,
    /// A note held while the value is over the threshold.
    NoteGate,
    PitchBend,
    ChannelPressure,
    ProgramChange,
}

impl MessageType {
    pub const COUNT: usize = 7;

    pub fn from_param(v: i32) -> Self {
        match v {
            1 => Self::Control14,
            2 => Self::NoteTrigger,
            3 => Self::NoteGate,
            4 => Self::PitchBend,
            5 => Self::ChannelPressure,
            6 => Self::ProgramChange,
            _ => Self::Control7,
        }
    }

    pub fn is_note(self) -> bool {
        matches!(self, Self::NoteTrigger | Self::NoteGate)
    }

    /// Highest value of the messages of this type (notes: unused).
    fn full_scale(self) -> u16 {
        match self {
            Self::Control14 | Self::PitchBend => 16383,
            _ => 127,
        }
    }
}

/// Response curve applied after the input range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Curve {
    #[default]
    Linear,
    /// Slow start, fast end.
    Exponential,
    /// Fast start, slow end (inverse of the exponential one).
    Logarithmic,
}

impl Curve {
    pub const COUNT: usize = 3;

    pub fn from_param(v: i32) -> Self {
        match v {
            1 => Self::Exponential,
            2 => Self::Logarithmic,
            _ => Self::Linear,
        }
    }

    /// Shapes a position in 0..1; 0 and 1 stay in place.
    pub fn apply(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        match self {
            Self::Linear => x,
            Self::Exponential => ((10f32.powf(x) - 1.0) / 9.0).clamp(0.0, 1.0),
            Self::Logarithmic => (1.0 + 9.0 * x).log10().clamp(0.0, 1.0),
        }
    }
}

/// Position of `value` in the input range, clamped to 0..1. `min > max` inverts the response;
/// an empty range is a step at `min`.
pub fn normalize(value: f32, min: f32, max: f32) -> f32 {
    let extent = max - min;
    if extent.abs() <= f32::EPSILON {
        return if value >= min { 1.0 } else { 0.0 };
    }
    ((value - min) / extent).clamp(0.0, 1.0)
}

fn quantize(x: f32, full_scale: u16) -> u16 {
    (x.clamp(0.0, 1.0) * f32::from(full_scale)).round() as u16
}

/// A MIDI message; channels are 0..15, data values 0..127 (pitch bend: 0..16383).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    NoteOn { channel: u8, note: u8, velocity: u8 },
    NoteOff { channel: u8, note: u8 },
    Control { channel: u8, controller: u8, value: u8 },
    PitchBend { channel: u8, value: u16 },
    Pressure { channel: u8, value: u8 },
    Program { channel: u8, program: u8 },
}

impl Message {
    /// Raw bytes of the message and how many of them are used.
    pub fn encode(self) -> ([u8; 3], usize) {
        let status = |kind: u8, channel: u8| kind | (channel & 0x0F);
        match self {
            Self::NoteOn { channel, note, velocity } => ([status(0x90, channel), note & 0x7F, velocity & 0x7F], 3),
            Self::NoteOff { channel, note } => ([status(0x80, channel), note & 0x7F, 0], 3),
            Self::Control { channel, controller, value } => ([status(0xB0, channel), controller & 0x7F, value & 0x7F], 3),
            Self::PitchBend { channel, value } => ([status(0xE0, channel), (value & 0x7F) as u8, ((value >> 7) & 0x7F) as u8], 3),
            Self::Pressure { channel, value } => ([status(0xD0, channel), value & 0x7F, 0], 2),
            Self::Program { channel, program } => ([status(0xC0, channel), program & 0x7F, 0], 2),
        }
    }
}

/// One mapping row.
#[derive(Debug, Clone, PartialEq)]
pub struct MappingConfig {
    pub enabled: bool,
    /// Name of the source channel (empty: the row has no source).
    pub source: String,
    pub kind: MessageType,
    /// Controller or note number, 0..127.
    pub number: u8,
    /// MIDI channel, 0..15.
    pub channel: u8,
    /// Input range mapped to the whole range of the message.
    pub min: f32,
    pub max: f32,
    pub curve: Curve,
    /// Fixed velocity of the notes, 1..127.
    pub velocity: u8,
    /// Channel (0..1) giving the velocity of the notes (empty: the fixed one).
    pub velocity_source: String,
}

impl Default for MappingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            source: String::new(),
            kind: MessageType::Control7,
            number: 0,
            channel: 0,
            min: 0.0,
            max: 1.0,
            curve: Curve::Linear,
            velocity: 100,
            velocity_source: String::new(),
        }
    }
}

impl MappingConfig {
    /// False for a 14-bit controller above 31, which has no LSB controller.
    pub fn is_valid(&self) -> bool {
        self.kind != MessageType::Control14 || self.number < 32
    }

    /// What the receiver sees: when it changes, the state of the mapping starts over.
    fn target(&self) -> (MessageType, u8, u8) {
        (self.kind, self.number, self.channel)
    }

    fn message(&self, value: u16, out: &mut Vec<Message>) {
        let channel = self.channel;
        let low = (value & 0x7F) as u8;
        match self.kind {
            MessageType::Control7 => out.push(Message::Control { channel, controller: self.number, value: low }),
            MessageType::Control14 => {
                out.push(Message::Control { channel, controller: self.number, value: ((value >> 7) & 0x7F) as u8 });
                out.push(Message::Control { channel, controller: self.number + 32, value: low });
            }
            MessageType::PitchBend => out.push(Message::PitchBend { channel, value }),
            MessageType::ChannelPressure => out.push(Message::Pressure { channel, value: low }),
            MessageType::ProgramChange => out.push(Message::Program { channel, program: low }),
            MessageType::NoteTrigger | MessageType::NoteGate => {}
        }
    }
}

/// Settings shared by all the mappings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Smallest change (fraction of the range) worth a message; also the hysteresis under the
    /// note threshold. The two ends of the range are always reached.
    pub deadband: f32,
    /// Most messages per second of each mapping (note offs are never delayed).
    pub max_rate: f32,
    /// Length of the triggered notes.
    pub note_length: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self { deadband: 0.0, max_rate: 60.0, note_length: Duration::from_millis(100) }
    }
}

#[derive(Debug, Clone, Copy)]
struct HeldNote {
    channel: u8,
    note: u8,
    /// End of a note of fixed length.
    until: Option<Instant>,
}

/// State of one mapping.
#[derive(Debug, Clone, Default)]
pub struct Mapping {
    target: Option<(MessageType, u8, u8)>,
    /// Last value sent and the shaped position it came from.
    last: Option<(u16, f32)>,
    last_send: Option<Instant>,
    held: Option<HeldNote>,
    gate: bool,
    /// A message is waiting for the rate limit.
    pending: bool,
}

impl Mapping {
    /// Releases the note and forgets what was sent: the next update sends the value again.
    pub fn silence(&mut self, out: &mut Vec<Message>) {
        self.release(out);
        self.last = None;
        self.gate = false;
        self.pending = false;
    }

    fn release(&mut self, out: &mut Vec<Message>) {
        if let Some(h) = self.held.take() {
            out.push(Message::NoteOff { channel: h.channel, note: h.note });
        }
    }

    /// True while a message is still to come without any change of the input.
    pub fn busy(&self) -> bool {
        self.pending || self.held.is_some_and(|h| h.until.is_some())
    }

    fn may_send(&self, max_rate: f32, now: Instant) -> bool {
        let interval = Duration::from_secs_f32(1.0 / max_rate.clamp(0.01, 100_000.0));
        self.last_send.is_none_or(|t| now.saturating_duration_since(t) >= interval)
    }

    /// Appends to `out` the messages due for the source value `input` (`None`: no source).
    pub fn update(&mut self, cfg: &MappingConfig, input: Option<f32>, velocity: Option<f32>, settings: &Settings, now: Instant, out: &mut Vec<Message>) {
        if self.target != Some(cfg.target()) {
            self.silence(out);
            self.target = Some(cfg.target());
        }
        let input = input.filter(|v| v.is_finite() && cfg.enabled && cfg.is_valid());
        let Some(input) = input else {
            self.silence(out);
            return;
        };
        let x = cfg.curve.apply(normalize(input, cfg.min, cfg.max));
        if cfg.kind.is_note() {
            self.update_note(cfg, x, velocity, settings, now, out);
        } else {
            self.update_value(cfg, x, settings, now, out);
        }
    }

    fn update_value(&mut self, cfg: &MappingConfig, x: f32, settings: &Settings, now: Instant, out: &mut Vec<Message>) {
        let value = quantize(x, cfg.kind.full_scale());
        let changed = self.last.is_none_or(|(sent, from)| {
            sent != value && ((x - from).abs() >= settings.deadband || x <= 0.0 || x >= 1.0)
        });
        self.pending = changed && !self.may_send(settings.max_rate, now);
        if changed && !self.pending {
            cfg.message(value, out);
            self.last = Some((value, x));
            self.last_send = Some(now);
        }
    }

    fn update_note(&mut self, cfg: &MappingConfig, x: f32, velocity: Option<f32>, settings: &Settings, now: Instant, out: &mut Vec<Message>) {
        let floor = if self.gate { NOTE_THRESHOLD - settings.deadband.max(0.0) } else { NOTE_THRESHOLD };
        let high = x >= floor;
        let rising = high && !self.gate;
        self.gate = high;
        if self.held.is_some_and(|h| h.until.is_some_and(|t| now >= t)) {
            self.release(out);
        }
        let trigger = cfg.kind == MessageType::NoteTrigger;
        let wanted = if trigger {
            // A short pulse that arrives too early is kept until the rate allows it.
            rising || self.pending
        } else {
            if !high {
                self.release(out);
            }
            high && self.held.is_none()
        };
        self.pending = wanted && !self.may_send(settings.max_rate, now);
        if wanted && !self.pending {
            let velocity = velocity
                .filter(|v| v.is_finite())
                .map_or(cfg.velocity, |v| quantize(v, 127) as u8)
                .clamp(1, 127);
            let until = trigger.then(|| now + settings.note_length);
            self.start_note(cfg, velocity, until, out);
            self.last_send = Some(now);
        }
    }

    fn start_note(&mut self, cfg: &MappingConfig, velocity: u8, until: Option<Instant>, out: &mut Vec<Message>) {
        self.release(out);
        out.push(Message::NoteOn { channel: cfg.channel, note: cfg.number, velocity });
        self.held = Some(HeldNote { channel: cfg.channel, note: cfg.number, until });
    }
}

#[derive(Debug, Clone, Copy)]
struct Wiggle {
    row: usize,
    start: Instant,
    /// Steps already played.
    done: usize,
}

/// A set of mappings with the solo helper.
///
/// `solo` is 0 for all the mappings, or the number (1-based) of the only one that sends. When
/// it changes to a mapping, that mapping makes a short wiggle, so that the MIDI mapping mode of
/// the receiver catches it. Program changes do not wiggle (they would load presets).
#[derive(Debug, Clone, Default)]
pub struct MidiMapper {
    rows: Vec<Mapping>,
    /// Solo of the previous update (`None`: no update yet, so nothing was "selected").
    solo: Option<usize>,
    wiggle: Option<Wiggle>,
    /// Channels (bit mask) on which a note was started.
    note_channels: u16,
}

impl MidiMapper {
    /// Appends to `out` the messages due now. `lookup` gives the value of a source channel.
    pub fn update(
        &mut self,
        configs: &[MappingConfig],
        lookup: impl Fn(&str) -> Option<f32>,
        settings: &Settings,
        solo: usize,
        now: Instant,
        out: &mut Vec<Message>,
    ) {
        let first = out.len();
        for row in self.rows.iter_mut().skip(configs.len()) {
            row.silence(out);
        }
        self.rows.resize_with(configs.len(), Mapping::default);
        if self.solo != Some(solo) {
            if let Some(w) = self.wiggle.take()
                && let Some(row) = self.rows.get_mut(w.row)
            {
                row.silence(out);
            }
            if self.solo.is_some() && solo >= 1 && solo <= configs.len() {
                self.rows[solo - 1].silence(out);
                self.wiggle = Some(Wiggle { row: solo - 1, start: now, done: 0 });
            }
            self.solo = Some(solo);
        }
        for (i, (cfg, row)) in configs.iter().zip(self.rows.iter_mut()).enumerate() {
            if solo != 0 && i + 1 != solo {
                row.silence(out);
                continue;
            }
            if let Some(w) = self.wiggle.as_mut().filter(|w| w.row == i) {
                if play_wiggle(w, row, cfg, now, out) {
                    continue;
                }
                self.wiggle = None;
            }
            let source = |name: &str| (!name.trim().is_empty()).then(|| lookup(name.trim())).flatten();
            row.update(cfg, source(&cfg.source), source(&cfg.velocity_source), settings, now, out);
        }
        for message in &out[first..] {
            if let Message::NoteOn { channel, .. } = message {
                self.note_channels |= 1 << (channel & 0x0F);
            }
        }
    }

    /// Releases every held note.
    pub fn release_all(&mut self, out: &mut Vec<Message>) {
        self.wiggle = None;
        for row in &mut self.rows {
            row.silence(out);
        }
    }

    /// Before closing the port: releases every held note, then sends "All Notes Off" on each
    /// channel that had a note.
    pub fn panic(&mut self, out: &mut Vec<Message>) {
        self.release_all(out);
        let channels = std::mem::take(&mut self.note_channels);
        out.extend((0..16u8).filter(|c| channels & (1 << c) != 0).map(|channel| Message::Control { channel, controller: ALL_NOTES_OFF, value: 0 }));
    }

    /// Forgets everything that was sent (new port): all the values are sent again.
    pub fn reset(&mut self) {
        self.rows.clear();
        self.wiggle = None;
        self.note_channels = 0;
    }

    /// True while messages are still to come without any change of the inputs.
    pub fn busy(&self) -> bool {
        self.wiggle.is_some() || self.rows.iter().any(Mapping::busy)
    }
}

/// Plays the steps of the wiggle that are due; false once it is over.
fn play_wiggle(w: &mut Wiggle, row: &mut Mapping, cfg: &MappingConfig, now: Instant, out: &mut Vec<Message>) -> bool {
    if !cfg.enabled || !cfg.is_valid() || cfg.kind == MessageType::ProgramChange {
        row.silence(out);
        return false;
    }
    let steps = if cfg.kind.is_note() { WIGGLE_NOTE_STEPS } else { WIGGLE.len() };
    let step = (now.saturating_duration_since(w.start).as_millis() / WIGGLE_STEP.as_millis()) as usize;
    if step >= steps {
        // The mapping then sends its current value again.
        row.silence(out);
        return false;
    }
    // One step per update at most: a slow frame must not swallow the movement.
    if w.done <= step {
        if cfg.kind.is_note() {
            if w.done == 0 {
                row.target = Some(cfg.target());
                row.start_note(cfg, cfg.velocity.clamp(1, 127), None, out);
            }
        } else {
            cfg.message(quantize(WIGGLE[step], cfg.kind.full_scale()), out);
        }
        w.done = step + 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn cfg(kind: MessageType, number: u8) -> MappingConfig {
        MappingConfig { source: "a".into(), kind, number, ..MappingConfig::default() }
    }

    fn step(m: &mut Mapping, c: &MappingConfig, v: f32, s: &Settings, now: Instant) -> Vec<Message> {
        let mut out = Vec::new();
        m.update(c, Some(v), None, s, now, &mut out);
        out
    }

    fn run(m: &mut MidiMapper, c: &[MappingConfig], v: Option<f32>, solo: usize, now: Instant) -> Vec<Message> {
        let mut out = Vec::new();
        m.update(c, |_| v, &Settings::default(), solo, now, &mut out);
        out
    }

    fn cc(controller: u8, value: u8) -> Message {
        Message::Control { channel: 0, controller, value }
    }

    const ON: Message = Message::NoteOn { channel: 0, note: 60, velocity: 100 };
    const OFF: Message = Message::NoteOff { channel: 0, note: 60 };

    #[test]
    fn range_and_curves() {
        assert_eq!(normalize(5.0, 0.0, 10.0), 0.5);
        assert_eq!(normalize(-1.0, 0.0, 10.0), 0.0);
        assert_eq!(normalize(11.0, 0.0, 10.0), 1.0);
        assert_eq!(normalize(2.0, 10.0, 0.0), 0.8);
        assert_eq!(normalize(1.0, 1.0, 1.0), 1.0);
        assert_eq!(normalize(0.9, 1.0, 1.0), 0.0);
        for curve in [Curve::Linear, Curve::Exponential, Curve::Logarithmic] {
            assert!(curve.apply(0.0).abs() < 1e-6 && (curve.apply(1.0) - 1.0).abs() < 1e-6, "{curve:?}");
        }
        assert!(Curve::Exponential.apply(0.5) < 0.5 && Curve::Logarithmic.apply(0.5) > 0.5);
        assert!((Curve::Logarithmic.apply(Curve::Exponential.apply(0.3)) - 0.3).abs() < 1e-5);
    }

    #[test]
    fn message_bytes() {
        assert_eq!(Message::NoteOn { channel: 2, note: 60, velocity: 9 }.encode(), ([0x92, 60, 9], 3));
        assert_eq!(Message::PitchBend { channel: 0, value: 8192 }.encode(), ([0xE0, 0, 0x40], 3));
        assert_eq!(Message::Pressure { channel: 15, value: 3 }.encode(), ([0xDF, 3, 0], 2));
        assert_eq!(Message::Program { channel: 1, program: 4 }.encode(), ([0xC1, 4, 0], 2));
    }

    #[test]
    fn value_types() {
        let t = Instant::now();
        let s = Settings::default();
        let send = |kind, number, v| step(&mut Mapping::default(), &cfg(kind, number), v, &s, t);
        assert_eq!(send(MessageType::Control7, 7, 2.0), vec![cc(7, 127)]);
        assert_eq!(send(MessageType::Control14, 1, 1.0), vec![cc(1, 127), cc(33, 127)]);
        assert_eq!(send(MessageType::Control14, 1, 0.5), vec![cc(1, 64), cc(33, 0)]);
        assert_eq!(send(MessageType::Control14, 40, 0.5), vec![]);
        assert_eq!(send(MessageType::PitchBend, 0, 1.0), vec![Message::PitchBend { channel: 0, value: 16383 }]);
        assert_eq!(send(MessageType::ChannelPressure, 0, 1.0), vec![Message::Pressure { channel: 0, value: 127 }]);
        assert_eq!(send(MessageType::ProgramChange, 0, 0.0), vec![Message::Program { channel: 0, program: 0 }]);
        assert_eq!(send(MessageType::Control7, 7, f32::NAN), vec![]);
    }

    #[test]
    fn sends_only_changes_beyond_the_deadband() {
        let t = Instant::now();
        let s = Settings { deadband: 0.1, ..Settings::default() };
        let c = cfg(MessageType::Control7, 7);
        let mut m = Mapping::default();
        assert_eq!(step(&mut m, &c, 0.5, &s, t).len(), 1);
        assert_eq!(step(&mut m, &c, 0.5, &s, ms(t, 100)), vec![]);
        assert_eq!(step(&mut m, &c, 0.55, &s, ms(t, 200)), vec![]);
        assert_eq!(step(&mut m, &c, 0.65, &s, ms(t, 300)).len(), 1);
        assert_eq!(step(&mut m, &c, 0.95, &s, ms(t, 400)).len(), 1);
        // The end of the range is reached even within the deadband.
        assert_eq!(step(&mut m, &c, 1.0, &s, ms(t, 500)), vec![cc(7, 127)]);
    }

    #[test]
    fn rate_limit_delays_then_sends_the_latest_value() {
        let t = Instant::now();
        let s = Settings { max_rate: 10.0, ..Settings::default() };
        let c = cfg(MessageType::Control7, 7);
        let mut m = Mapping::default();
        assert_eq!(step(&mut m, &c, 0.0, &s, t).len(), 1);
        assert_eq!(step(&mut m, &c, 0.5, &s, ms(t, 40)), vec![]);
        assert!(m.busy());
        assert_eq!(step(&mut m, &c, 1.0, &s, ms(t, 120)), vec![cc(7, 127)]);
        assert!(!m.busy());
    }

    #[test]
    fn gate_note_follows_the_value_with_hysteresis() {
        let t = Instant::now();
        let s = Settings { deadband: 0.1, ..Settings::default() };
        let c = cfg(MessageType::NoteGate, 60);
        let mut m = Mapping::default();
        assert_eq!(step(&mut m, &c, 0.45, &s, t), vec![]);
        assert_eq!(step(&mut m, &c, 0.6, &s, ms(t, 100)), vec![ON]);
        assert_eq!(step(&mut m, &c, 0.45, &s, ms(t, 200)), vec![]);
        // A note off is never delayed by the rate limit.
        assert_eq!(step(&mut m, &c, 0.0, &s, ms(t, 201)), vec![OFF]);
    }

    #[test]
    fn triggered_note_has_a_fixed_length_and_a_velocity_source() {
        let t = Instant::now();
        let s = Settings::default();
        let c = cfg(MessageType::NoteTrigger, 60);
        let mut m = Mapping::default();
        let mut out = Vec::new();
        m.update(&c, Some(1.0), Some(0.5), &s, t, &mut out);
        assert_eq!(out, vec![Message::NoteOn { channel: 0, note: 60, velocity: 64 }]);
        assert!(m.busy());
        assert_eq!(step(&mut m, &c, 1.0, &s, ms(t, 50)), vec![]);
        assert_eq!(step(&mut m, &c, 1.0, &s, ms(t, 110)), vec![OFF]);
        // Still high: no new note until the value rises again.
        assert_eq!(step(&mut m, &c, 1.0, &s, ms(t, 200)), vec![]);
        assert_eq!(step(&mut m, &c, 0.0, &s, ms(t, 210)), vec![]);
        assert_eq!(step(&mut m, &c, 1.0, &s, ms(t, 220)), vec![ON]);
        // Retrigger while the note sounds: released first.
        assert_eq!(step(&mut m, &c, 0.0, &s, ms(t, 240)), vec![]);
        assert_eq!(step(&mut m, &c, 1.0, &s, ms(t, 260)), vec![OFF, ON]);
    }

    #[test]
    fn a_short_pulse_survives_the_rate_limit() {
        let t = Instant::now();
        let s = Settings { max_rate: 2.0, note_length: Duration::from_millis(10), ..Settings::default() };
        let c = cfg(MessageType::NoteTrigger, 60);
        let mut m = Mapping::default();
        assert_eq!(step(&mut m, &c, 1.0, &s, t), vec![ON]);
        assert_eq!(step(&mut m, &c, 0.0, &s, ms(t, 20)), vec![OFF]);
        assert_eq!(step(&mut m, &c, 1.0, &s, ms(t, 40)), vec![]);
        assert_eq!(step(&mut m, &c, 0.0, &s, ms(t, 60)), vec![]);
        assert_eq!(step(&mut m, &c, 0.0, &s, ms(t, 600)), vec![ON]);
    }

    #[test]
    fn no_note_stays_stuck() {
        let t = Instant::now();
        let base = cfg(MessageType::NoteGate, 60);
        let sounding = || {
            let mut m = MidiMapper::default();
            assert_eq!(run(&mut m, std::slice::from_ref(&base), Some(1.0), 0, t), vec![ON]);
            m
        };
        let later = ms(t, 100);
        // Disabled, source gone, row removed.
        let disabled = MappingConfig { enabled: false, ..base.clone() };
        assert_eq!(run(&mut sounding(), &[disabled], Some(1.0), 0, later), vec![OFF]);
        assert_eq!(run(&mut sounding(), std::slice::from_ref(&base), None, 0, later), vec![OFF]);
        assert_eq!(run(&mut sounding(), &[], Some(1.0), 0, later), vec![OFF]);
        // Note number changed: the old one is released.
        let moved = MappingConfig { number: 62, ..base.clone() };
        assert_eq!(run(&mut sounding(), &[moved], Some(1.0), 0, later)[0], OFF);
        // Excluded by solo.
        let two = [base.clone(), cfg(MessageType::Control7, 7)];
        let mut m = MidiMapper::default();
        run(&mut m, &two, Some(1.0), 0, t);
        assert!(run(&mut m, &two, Some(1.0), 2, later).contains(&OFF));
        // Shutdown.
        let mut out = Vec::new();
        let mut m = sounding();
        m.panic(&mut out);
        assert_eq!(out, vec![OFF, cc(ALL_NOTES_OFF, 0)]);
        out.clear();
        m.panic(&mut out);
        assert_eq!(out, vec![]);
    }

    #[test]
    fn solo_wiggles_the_selected_mapping_only() {
        let t = Instant::now();
        let rows = [cfg(MessageType::Control7, 20), cfg(MessageType::Control7, 21)];
        let mut m = MidiMapper::default();
        assert_eq!(run(&mut m, &rows, Some(1.0), 0, t), vec![cc(20, 127), cc(21, 127)]);
        let mut seen = Vec::new();
        for k in 1..=10 {
            seen.extend(run(&mut m, &rows, Some(1.0), 2, ms(t, 100 * k)));
        }
        // The five steps of the wiggle, then the current value again.
        let expected: Vec<_> = [32, 95, 32, 95, 64, 127].map(|v| cc(21, v)).to_vec();
        assert_eq!(seen, expected);
        assert!(!m.busy());
        // Back to all: the excluded mapping sends its value again.
        assert_eq!(run(&mut m, &rows, Some(1.0), 0, ms(t, 2000)), vec![cc(20, 127)]);
    }

    #[test]
    fn solo_wiggle_of_a_note_and_without_source() {
        let t = Instant::now();
        let rows = [MappingConfig { source: String::new(), ..cfg(MessageType::NoteGate, 60) }];
        let mut m = MidiMapper::default();
        assert_eq!(run(&mut m, &rows, None, 0, t), vec![]);
        assert_eq!(run(&mut m, &rows, None, 1, ms(t, 10)), vec![ON]);
        assert!(m.busy());
        assert_eq!(run(&mut m, &rows, None, 1, ms(t, 110)), vec![]);
        assert_eq!(run(&mut m, &rows, None, 1, ms(t, 250)), vec![OFF]);
        // A project opened with a solo does not wiggle.
        assert_eq!(run(&mut MidiMapper::default(), &rows, None, 1, t), vec![]);
    }
}
