//! `channels.midi_in`: a MIDI input device as channels.
//!
//! Channels: `cc_<n>` (controller n, 0..1, published once received), `note` (last note, 0..127),
//! `velocity` (0..1), `gate` (1 while a note is held), `pitch_bend` (0..1, 0.5 at rest),
//! `mod_wheel` (controller 1, 0..1) and `learned` (value of the learned controller).
//!
//! Messages are received on the thread of midir and applied to a shared [`State`]; the render
//! thread reads it with `try_lock` (it never waits). The device is chosen by name in the
//! `device` parameter (exact name, else the start of the name; empty: the first one); when it
//! is absent the node shows `<name> (indisponible)` and tries again every [`RETRY`].
//!
//! Learning: while `learn` is on, the next controller received is memorized. An operator
//! cannot write a parameter, so the memorized controller is shown on the node and published
//! on `learned`; type its number in `learned_cc` to keep it in the project.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use midir::{Ignore, MidiInput, MidiInputConnection};

use crate::{Context, OpResult, Operator, operator};

/// Delay between two attempts to find a missing device (and two checks that it is still there).
const RETRY: Duration = Duration::from_secs(2);

/// A decoded MIDI message that matters to the node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    NoteOn { channel: u8, note: u8, velocity: u8 },
    NoteOff { channel: u8, note: u8 },
    ControlChange { channel: u8, controller: u8, value: u8 },
    /// 14-bit value, 0..16383 (8192 at rest).
    PitchBend { channel: u8, value: u16 },
}

/// Decodes a raw MIDI message (channel 0..15). Unused messages (clock, sysex, aftertouch...)
/// and truncated ones give `None`. A note on with velocity 0 is a note off.
pub fn parse(bytes: &[u8]) -> Option<Event> {
    let status = *bytes.first()?;
    let channel = status & 0x0F;
    let data = |i: usize| bytes.get(i).copied().filter(|b| *b < 0x80);
    match status & 0xF0 {
        0x80 => Some(Event::NoteOff { channel, note: data(1)? }),
        0x90 => {
            let (note, velocity) = (data(1)?, data(2)?);
            Some(if velocity == 0 { Event::NoteOff { channel, note } } else { Event::NoteOn { channel, note, velocity } })
        }
        0xB0 => Some(Event::ControlChange { channel, controller: data(1)?, value: data(2)? }),
        0xE0 => Some(Event::PitchBend { channel, value: u16::from(data(1)?) | (u16::from(data(2)?) << 7) }),
        _ => None,
    }
}

/// What the device said, as the channels need it.
#[derive(Debug, Clone)]
pub struct State {
    /// MIDI channel listened to, 1..16 (0: all).
    pub channel: u8,
    pub learn: bool,
    /// Controller memorized by the learning of this session.
    pub learned: Option<u8>,
    cc: [Option<f32>; 128],
    note: u8,
    velocity: f32,
    held: Vec<u8>,
    pitch_bend: f32,
}

impl Default for State {
    fn default() -> Self {
        Self { channel: 0, learn: false, learned: None, cc: [None; 128], note: 0, velocity: 0.0, held: Vec::new(), pitch_bend: 0.5 }
    }
}

impl State {
    pub fn apply(&mut self, event: Event) {
        let channel = match event {
            Event::NoteOn { channel, .. } | Event::NoteOff { channel, .. } | Event::ControlChange { channel, .. } | Event::PitchBend { channel, .. } => channel,
        };
        if self.channel != 0 && channel + 1 != self.channel {
            return;
        }
        match event {
            Event::NoteOn { note, velocity, .. } => {
                self.held.retain(|n| *n != note);
                self.held.push(note);
                self.note = note;
                self.velocity = f32::from(velocity) / 127.0;
            }
            Event::NoteOff { note, .. } => {
                self.held.retain(|n| *n != note);
                if let Some(last) = self.held.last() {
                    self.note = *last;
                }
            }
            Event::ControlChange { controller, value, .. } => {
                if self.learn {
                    self.learned = Some(controller);
                    self.learn = false;
                }
                self.cc[usize::from(controller)] = Some(f32::from(value) / 127.0);
            }
            Event::PitchBend { value, .. } => self.pitch_bend = f32::from(value) / 16383.0,
        }
    }

    /// Value of controller `n`, if one was received.
    pub fn cc(&self, n: u8) -> Option<f32> {
        self.cc.get(usize::from(n)).copied().flatten()
    }

    /// The channels of the node. `learned_cc` is the controller of the parameter (-1: none);
    /// the one memorized by learning takes precedence over it.
    pub fn channels(&self, learned_cc: i32) -> Vec<(String, f32)> {
        let mut out = vec![
            ("note".to_string(), f32::from(self.note)),
            ("velocity".to_string(), self.velocity),
            ("gate".to_string(), if self.held.is_empty() { 0.0 } else { 1.0 }),
            ("pitch_bend".to_string(), self.pitch_bend),
            ("mod_wheel".to_string(), self.cc(1).unwrap_or(0.0)),
        ];
        let learned = self.learned.or(u8::try_from(learned_cc).ok().filter(|c| *c < 128));
        out.push(("learned".to_string(), learned.and_then(|c| self.cc(c)).unwrap_or(0.0)));
        for (n, v) in self.cc.iter().enumerate() {
            if let Some(v) = v {
                out.push((format!("cc_{n}"), *v));
            }
        }
        out
    }
}

/// Names of the available MIDI input devices (empty if MIDI cannot be initialized).
pub fn input_devices() -> Vec<String> {
    let Ok(input) = MidiInput::new("projekt-list") else { return Vec::new() };
    input.ports().iter().filter_map(|p| input.port_name(p).ok()).collect()
}

/// Index in `names` of the device asked for: exact name, else name starting with `wanted`,
/// else (empty `wanted`) the first one. ALSA names carry a client number suffix, hence the
/// prefix match.
pub fn pick_device(names: &[String], wanted: &str) -> Option<usize> {
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return if names.is_empty() { None } else { Some(0) };
    }
    names.iter().position(|n| n == wanted).or_else(|| names.iter().position(|n| n.starts_with(wanted)))
}

struct Connection {
    wanted: String,
    name: String,
    _connection: MidiInputConnection<()>,
}

fn connect(wanted: &str, state: &Arc<Mutex<State>>) -> Result<Option<Connection>, String> {
    let mut input = MidiInput::new("projekt").map_err(|e| projekt_i18n::t!("node.channels.midi_in.error.init", e = e))?;
    input.ignore(Ignore::All);
    let ports = input.ports();
    let names: Vec<String> = ports.iter().map(|p| input.port_name(p).unwrap_or_default()).collect();
    let Some(index) = pick_device(&names, wanted) else { return Ok(None) };
    let shared = state.clone();
    let connection = input
        .connect(
            &ports[index],
            "projekt-in",
            move |_, bytes, _| {
                if let Some(event) = parse(bytes)
                    && let Ok(mut s) = shared.lock()
                {
                    s.apply(event);
                }
            },
            (),
        )
        .map_err(|e| projekt_i18n::t!("node.channels.midi_in.error.init", e = e))?;
    Ok(Some(Connection { wanted: wanted.to_string(), name: names[index].clone(), _connection: connection }))
}

#[derive(Default)]
struct MidiIn {
    state: Arc<Mutex<State>>,
    connection: Option<Connection>,
    last_attempt: Option<Instant>,
    devices: Vec<String>,
    wanted: String,
    failure: Option<String>,
    /// Last values read, kept when the state is locked by the MIDI thread.
    last: Vec<(String, f32)>,
    learned_shown: Option<u8>,
    learning: bool,
}

impl Operator for MidiIn {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let wanted = ctx.params.text("device");
        self.wanted = wanted.clone();
        let now = Instant::now();
        let changed = self.connection.as_ref().is_some_and(|c| c.wanted != wanted);
        if changed {
            self.connection = None;
            self.last_attempt = None;
        }
        // Connection lost? Checked at the pace of the retries (listing the ports is not free).
        let due = self.last_attempt.is_none_or(|t| now.saturating_duration_since(t) >= RETRY);
        if due {
            self.last_attempt = Some(now);
            self.devices = input_devices();
            if self.connection.as_ref().is_some_and(|c| !self.devices.contains(&c.name)) {
                self.connection = None;
            }
            if self.connection.is_none() {
                match connect(&wanted, &self.state) {
                    Ok(c) => {
                        self.connection = c;
                        self.failure = None;
                    }
                    Err(e) => self.failure = Some(e),
                }
            }
        }
        let learned_cc = ctx.params.int("learned_cc");
        let learn = ctx.params.bool("learn");
        if let Ok(mut s) = self.state.try_lock() {
            s.channel = u8::try_from(ctx.params.int("channel").clamp(0, 16)).unwrap_or(0);
            if learn && !self.learning {
                s.learned = None;
            }
            s.learn = learn && s.learned.is_none() && self.connection.is_some();
            self.learned_shown = s.learned;
            self.learning = learn;
            self.last = s.channels(learned_cc);
        }
        Ok(OpResult::Channels(self.last.clone()))
    }

    fn info(&self) -> Option<String> {
        if let Some(e) = &self.failure {
            return Some(e.clone());
        }
        let mut lines = Vec::new();
        match &self.connection {
            Some(c) => lines.push(projekt_i18n::t!("node.channels.midi_in.info.connected", name = c.name)),
            None => {
                let name = if self.wanted.trim().is_empty() { self.devices.first().cloned().unwrap_or_default() } else { self.wanted.clone() };
                lines.push(projekt_i18n::t!("node.channels.midi_in.info.unavailable", name = name).trim().to_string());
            }
        }
        let list = if self.devices.is_empty() { projekt_i18n::t!("node.channels.midi_in.info.no_device") } else { self.devices.join(", ") };
        lines.push(projekt_i18n::t!("node.channels.midi_in.info.devices", list = list));
        match (self.learned_shown, self.learning) {
            (Some(cc), _) => lines.push(projekt_i18n::t!("node.channels.midi_in.info.learned", cc = cc)),
            (None, true) => lines.push(projekt_i18n::t!("node.channels.midi_in.info.learning")),
            _ => {}
        }
        Some(lines.join("\n"))
    }
}

operator!("channels.midi_in", MidiIn);

#[cfg(test)]
mod tests {
    use super::*;

    fn value(channels: &[(String, f32)], name: &str) -> Option<f32> {
        channels.iter().find(|(n, _)| n == name).map(|(_, v)| *v)
    }

    #[test]
    fn parses_the_messages_that_matter() {
        assert_eq!(parse(&[0x91, 60, 100]), Some(Event::NoteOn { channel: 1, note: 60, velocity: 100 }));
        assert_eq!(parse(&[0x91, 60, 0]), Some(Event::NoteOff { channel: 1, note: 60 }));
        assert_eq!(parse(&[0x80, 60, 64]), Some(Event::NoteOff { channel: 0, note: 60 }));
        assert_eq!(parse(&[0xB2, 74, 127]), Some(Event::ControlChange { channel: 2, controller: 74, value: 127 }));
        assert_eq!(parse(&[0xE0, 0x00, 0x40]), Some(Event::PitchBend { channel: 0, value: 8192 }));
        assert_eq!(parse(&[0xE0, 0x7F, 0x7F]), Some(Event::PitchBend { channel: 0, value: 16383 }));
        assert_eq!(parse(&[0xF8]), None);
        assert_eq!(parse(&[0xB0, 74]), None);
        assert_eq!(parse(&[0xB0, 200, 1]), None);
        assert_eq!(parse(&[]), None);
    }

    #[test]
    fn controllers_are_normalized() {
        let mut s = State::default();
        s.apply(parse(&[0xB0, 7, 127]).unwrap());
        s.apply(parse(&[0xB0, 1, 0]).unwrap());
        let c = s.channels(-1);
        assert_eq!(value(&c, "cc_7"), Some(1.0));
        assert_eq!(value(&c, "mod_wheel"), Some(0.0));
        assert_eq!(value(&c, "cc_8"), None);
    }

    #[test]
    fn notes_gate_and_velocity() {
        let mut s = State::default();
        s.apply(parse(&[0x90, 60, 127]).unwrap());
        s.apply(parse(&[0x90, 64, 64]).unwrap());
        let c = s.channels(-1);
        assert_eq!(value(&c, "note"), Some(64.0));
        assert_eq!(value(&c, "gate"), Some(1.0));
        assert!((value(&c, "velocity").unwrap() - 64.0 / 127.0).abs() < 1e-6);
        s.apply(parse(&[0x80, 64, 0]).unwrap());
        assert_eq!(value(&s.channels(-1), "note"), Some(60.0));
        assert_eq!(value(&s.channels(-1), "gate"), Some(1.0));
        s.apply(parse(&[0x80, 60, 0]).unwrap());
        assert_eq!(value(&s.channels(-1), "gate"), Some(0.0));
    }

    #[test]
    fn pitch_bend_rests_at_one_half() {
        let mut s = State::default();
        assert_eq!(value(&s.channels(-1), "pitch_bend"), Some(0.5));
        s.apply(parse(&[0xE0, 0x7F, 0x7F]).unwrap());
        assert_eq!(value(&s.channels(-1), "pitch_bend"), Some(1.0));
    }

    #[test]
    fn midi_channel_filter() {
        let mut s = State { channel: 2, ..State::default() };
        s.apply(parse(&[0xB0, 10, 127]).unwrap());
        assert_eq!(s.cc(10), None);
        s.apply(parse(&[0xB1, 10, 127]).unwrap());
        assert_eq!(s.cc(10), Some(1.0));
    }

    #[test]
    fn learning_memorizes_the_next_controller_once() {
        let mut s = State { learn: true, ..State::default() };
        s.apply(parse(&[0xB0, 21, 64]).unwrap());
        s.apply(parse(&[0xB0, 22, 127]).unwrap());
        assert_eq!(s.learned, Some(21));
        assert!(!s.learn);
        let c = s.channels(-1);
        assert!((value(&c, "learned").unwrap() - 64.0 / 127.0).abs() < 1e-6);
        // Without learning, the parameter designates the controller.
        let mut p = State::default();
        p.apply(parse(&[0xB0, 5, 127]).unwrap());
        assert_eq!(value(&p.channels(5), "learned"), Some(1.0));
        assert_eq!(value(&p.channels(-1), "learned"), Some(0.0));
    }

    #[test]
    fn device_choice_by_name() {
        let names = vec!["Launchpad MK2 24:0".to_string(), "Keystation 25:0".to_string()];
        assert_eq!(pick_device(&names, ""), Some(0));
        assert_eq!(pick_device(&names, "Keystation 25:0"), Some(1));
        assert_eq!(pick_device(&names, "Keystation"), Some(1));
        assert_eq!(pick_device(&names, "Absent"), None);
        assert_eq!(pick_device(&[], ""), None);
    }
}
