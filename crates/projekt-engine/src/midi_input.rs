//! MIDI input shared by `channels.midi_in` and the MIDI Learn of the application: decoding of
//! messages, device listing and choice, and a listener on every device.

use midir::{Ignore, MidiInput, MidiInputConnection};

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

/// A control message seen by [`listen`], for MIDI Learn.
#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    /// Name of the device, as listed by [`input_devices`].
    pub device: String,
    /// MIDI channel, 1..16.
    pub channel: u8,
    pub control: Control,
}

/// Control moved: a controller or a note, with its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Cc(u8),
    Note(u8),
}

impl Control {
    /// Name of the channel `channels.midi_in` publishes for this control.
    pub fn channel_name(self) -> String {
        match self {
            Control::Cc(n) => format!("cc{n}"),
            Control::Note(n) => format!("note{n}"),
        }
    }
}

/// Listeners on every input device, closed when dropped.
pub struct Listener {
    _connections: Vec<MidiInputConnection<()>>,
}

/// Listens to every MIDI input device and sends each controller or note-on message to `send`
/// (called on the thread of midir). Devices plugged in later are not seen: call again.
pub fn listen(send: impl Fn(Heard) + Send + Clone + 'static) -> Listener {
    let mut connections = Vec::new();
    let Ok(probe) = MidiInput::new("projekt-learn") else { return Listener { _connections: connections } };
    for index in 0..probe.ports().len() {
        let Ok(mut input) = MidiInput::new("projekt-learn") else { continue };
        input.ignore(Ignore::All);
        let ports = input.ports();
        let Some(port) = ports.get(index) else { continue };
        let Ok(device) = input.port_name(port) else { continue };
        let send = send.clone();
        let name = device.clone();
        let connection = input.connect(
            port,
            "projekt-learn-in",
            move |_, bytes, _| {
                let heard = match parse(bytes) {
                    Some(Event::ControlChange { channel, controller, .. }) => Some((channel, Control::Cc(controller))),
                    Some(Event::NoteOn { channel, note, .. }) => Some((channel, Control::Note(note))),
                    _ => None,
                };
                if let Some((channel, control)) = heard {
                    send(Heard { device: name.clone(), channel: channel + 1, control });
                }
            },
            (),
        );
        if let Ok(c) = connection {
            connections.push(c);
        }
    }
    Listener { _connections: connections }
}

