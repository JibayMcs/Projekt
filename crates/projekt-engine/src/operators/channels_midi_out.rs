//! `channels.midi_out`: sends the channels of its input as MIDI messages, through the mapping
//! rows of the parameters (see [`crate::midi_map`]), and passes them through to its output.
//!
//! Port: on Linux the node creates a virtual ALSA sequencer port named after `port_name`, that
//! other programs (Ableton Live under Wine included) see as a MIDI input; it can instead
//! connect to an existing port by name. midir has no virtual port on Windows, where the node
//! always connects to an existing one (loopMIDI, Windows MIDI Services). A missing port is
//! looked for again every [`RETRY`].
//!
//! No stuck notes: the held notes are released, followed by "All Notes Off", when the port
//! changes and when the operator is dropped (node deleted, application closed). The input is
//! optional so that unlinking it releases the notes too. Nothing is sent offline (export).

use std::time::{Duration, Instant};

use midir::{MidiOutput, MidiOutputConnection};

use crate::midi_map::{Curve, MappingConfig, Message, MessageType, MidiMapper, Settings};
use crate::{Context, OpResult, Operator, Params, operator};

/// Delay between two attempts to open a port (and two checks that it is still there).
const RETRY: Duration = Duration::from_secs(2);
/// Number of mapping rows (the one of the node definition).
pub(super) const ROWS: usize = 16;
/// Name of the port when `port_name` is empty.
const DEFAULT_NAME: &str = "Projekt";

/// The port asked for by the parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wanted {
    /// Create a virtual port (never true where midir cannot).
    create: bool,
    name: String,
}

impl Wanted {
    fn new(mode: i32, name: &str) -> Self {
        let name = name.trim();
        let name = if name.is_empty() { DEFAULT_NAME } else { name };
        Self { create: cfg!(unix) && mode == 0, name: name.to_string() }
    }
}

/// Names of the available MIDI output ports (empty if MIDI cannot be initialized).
pub fn output_ports() -> Vec<String> {
    let Ok(output) = MidiOutput::new("projekt-list") else { return Vec::new() };
    output.ports().iter().filter_map(|p| output.port_name(p).ok()).collect()
}

/// Index in `names` of the port asked for: exact name, else start of the name, else part of it
/// (ALSA names read `client:port 24:0`).
pub fn find_port(names: &[String], wanted: &str) -> Option<usize> {
    names
        .iter()
        .position(|n| n == wanted)
        .or_else(|| names.iter().position(|n| n.starts_with(wanted)))
        .or_else(|| names.iter().position(|n| n.contains(wanted)))
}

#[cfg(unix)]
fn create_port(name: &str) -> Result<MidiOutputConnection, String> {
    use midir::os::unix::VirtualOutput;
    MidiOutput::new(name)
        .map_err(|e| projekt_i18n::t!("node.channels.midi_out.error.init", e = e))?
        .create_virtual(name)
        .map_err(|e| projekt_i18n::t!("node.channels.midi_out.error.init", e = e))
}

#[cfg(not(unix))]
fn create_port(name: &str) -> Result<MidiOutputConnection, String> {
    Err(projekt_i18n::t!("node.channels.midi_out.error.init", e = name))
}

/// An open port: virtual, or connected to an existing one.
struct Port {
    /// Name of the virtual port, or full name of the existing one.
    name: String,
    connection: MidiOutputConnection,
}

impl Port {
    /// `Ok(None)`: the existing port asked for is absent.
    fn open(wanted: &Wanted) -> Result<Option<Self>, String> {
        if wanted.create {
            let connection = create_port(&wanted.name)?;
            return Ok(Some(Self { name: wanted.name.clone(), connection }));
        }
        let output = MidiOutput::new("projekt").map_err(|e| projekt_i18n::t!("node.channels.midi_out.error.init", e = e))?;
        let ports = output.ports();
        let names: Vec<String> = ports.iter().map(|p| output.port_name(p).unwrap_or_default()).collect();
        let Some(index) = find_port(&names, &wanted.name) else { return Ok(None) };
        let connection = output
            .connect(&ports[index], "projekt-out")
            .map_err(|e| projekt_i18n::t!("node.channels.midi_out.error.init", e = e))?;
        Ok(Some(Self { name: names[index].clone(), connection }))
    }

    /// Sends the messages; a failed one is not retried (a lost port is detected and reopened),
    /// and the others are still sent.
    fn send(&mut self, messages: &[Message]) -> Result<(), String> {
        send_each(messages, |bytes| self.connection.send(bytes))
    }
}

/// Encodes and sends each message with `send`, all of them even after a failure. The first
/// failure is returned as a message for the user.
fn send_each<E: std::fmt::Display>(messages: &[Message], mut send: impl FnMut(&[u8]) -> Result<(), E>) -> Result<(), String> {
    let mut failure = None;
    for message in messages {
        let (bytes, len) = message.encode();
        if let Err(e) = send(&bytes[..len]) {
            failure.get_or_insert_with(|| e.to_string());
        }
    }
    match failure {
        Some(e) => Err(projekt_i18n::t!("node.channels.midi_out.error.send", e = e)),
        None => Ok(()),
    }
}

fn byte(value: i32, min: u8, max: u8) -> u8 {
    value.clamp(i32::from(min), i32::from(max)) as u8
}

/// The mapping rows of the parameters (shared with `ableton.control`).
pub(super) fn rows(params: &Params<'_>) -> Vec<MappingConfig> {
    (1..=ROWS)
        .map(|n| {
            let id = |field: &str| format!("m{n}_{field}");
            MappingConfig {
                enabled: params.bool(&id("enabled")),
                source: params.text(&id("channel")),
                kind: MessageType::from_param(params.int(&id("type"))),
                number: byte(params.int(&id("number")), 0, 127),
                channel: byte(params.int(&id("midi_channel")), 1, 16) - 1,
                min: params.float(&id("min")),
                max: params.float(&id("max")),
                curve: Curve::from_param(params.int(&id("curve"))),
                velocity: byte(params.int(&id("velocity")), 1, 127),
                velocity_source: params.text(&id("velocity_channel")),
            }
        })
        .collect()
}

/// Shared settings and solo row of the parameters (shared with `ableton.control`).
pub(super) fn settings(params: &Params<'_>) -> (Settings, usize) {
    let settings = Settings {
        deadband: params.float("deadband").clamp(0.0, 0.5),
        max_rate: params.float("max_rate"),
        note_length: Duration::from_secs_f32(params.float("note_length").clamp(1.0, 60_000.0) / 1000.0),
    };
    (settings, usize::try_from(params.int("solo")).unwrap_or(0).min(ROWS))
}

/// Row numbers (1-based) joined for a message.
fn numbers(rows: impl Iterator<Item = usize>) -> String {
    rows.map(|i| (i + 1).to_string()).collect::<Vec<_>>().join(", ")
}

/// What the node says about its mappings (shared with `ableton.control`).
pub(super) fn describe(configs: &[MappingConfig], channels: &[(String, f32)], solo: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let used = |c: &MappingConfig| c.enabled && !c.source.trim().is_empty();
    let count = configs.iter().filter(|c| used(c)).count();
    lines.push(projekt_i18n::t!("node.channels.midi_out.info.mappings", count = count));
    let invalid = numbers(configs.iter().enumerate().filter(|(_, c)| c.enabled && !c.is_valid()).map(|(i, _)| i));
    if !invalid.is_empty() {
        lines.push(projekt_i18n::t!("node.channels.midi_out.info.invalid_cc14", rows = invalid));
    }
    let missing = numbers(
        configs
            .iter()
            .enumerate()
            .filter(|(_, c)| used(c) && !channels.iter().any(|(n, _)| n == c.source.trim()))
            .map(|(i, _)| i),
    );
    if !missing.is_empty() {
        lines.push(projekt_i18n::t!("node.channels.midi_out.info.missing_channel", rows = missing));
    }
    if solo > 0 {
        lines.push(projekt_i18n::t!("node.channels.midi_out.info.solo", n = solo));
    }
    lines
}

#[derive(Default)]
struct MidiOut {
    port: Option<Port>,
    wanted: Option<Wanted>,
    mapper: MidiMapper,
    last_attempt: Option<Instant>,
    /// Existing ports seen at the last attempt (to tell the user what there is).
    ports: Vec<String>,
    failure: Option<String>,
    lines: Vec<String>,
}

impl MidiOut {
    /// Releases the notes and closes the port.
    fn close(&mut self) {
        if let Some(port) = self.port.as_mut() {
            let mut out = Vec::new();
            self.mapper.panic(&mut out);
            // Logged: the port is dropped anyway, but its notes may be left on the synth.
            if let Err(e) = port.send(&out) {
                eprintln!("{}", projekt_i18n::t!("node.channels.midi_out.error.close", e = e));
            }
        }
        self.port = None;
        self.mapper.reset();
    }

    /// Opens the port or checks that it is still there, at the pace of [`RETRY`].
    fn maintain(&mut self, wanted: &Wanted, now: Instant) {
        if self.wanted.as_ref() != Some(wanted) {
            self.close();
            self.wanted = Some(wanted.clone());
            self.last_attempt = None;
            self.failure = None;
        }
        if self.last_attempt.is_some_and(|t| now.saturating_duration_since(t) < RETRY) {
            return;
        }
        // A virtual port belongs to the node: it cannot disappear.
        if wanted.create && self.port.is_some() {
            return;
        }
        self.last_attempt = Some(now);
        if !wanted.create {
            self.ports = output_ports();
            if self.port.as_ref().is_some_and(|p| !self.ports.contains(&p.name)) {
                self.port = None;
                self.mapper.reset();
            }
        }
        if self.port.is_none() {
            match Port::open(wanted) {
                Ok(port) => {
                    self.port = port;
                    self.failure = None;
                }
                Err(e) => self.failure = Some(e),
            }
        }
    }

    fn status(&self) -> Option<String> {
        if let Some(e) = &self.failure {
            return Some(e.clone());
        }
        let wanted = self.wanted.as_ref()?;
        Some(match &self.port {
            Some(p) if wanted.create => projekt_i18n::t!("node.channels.midi_out.info.virtual", name = p.name),
            Some(p) => projekt_i18n::t!("node.channels.midi_out.info.connected", name = p.name),
            None => {
                let list = if self.ports.is_empty() { projekt_i18n::t!("node.channels.midi_out.info.no_port") } else { self.ports.join(", ") };
                if cfg!(windows) {
                    projekt_i18n::t!("node.channels.midi_out.info.missing_windows", name = wanted.name, list = list)
                } else {
                    projekt_i18n::t!("node.channels.midi_out.info.missing", name = wanted.name, list = list)
                }
            }
        })
    }
}

impl Drop for MidiOut {
    fn drop(&mut self) {
        self.close();
    }
}

impl Operator for MidiOut {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    /// Not ready while a note end, a delayed value or a wiggle is due: the node is then
    /// recomputed even if time stands still.
    fn ready(&self) -> bool {
        self.port.is_none() || !self.mapper.busy()
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let channels = ctx.channels("input").to_vec();
        if ctx.offline() {
            self.close();
            self.wanted = None;
            self.lines.clear();
            return Ok(OpResult::Channels(channels));
        }
        let now = ctx.now();
        let wanted = Wanted::new(ctx.params.int("port_mode"), &ctx.params.text("port_name"));
        self.maintain(&wanted, now);
        let configs = rows(&ctx.params);
        let (settings, solo) = settings(&ctx.params);
        // Without a port nothing advances: every value is due when it opens.
        if let Some(port) = self.port.as_mut() {
            let mut out = Vec::new();
            let lookup = |name: &str| channels.iter().find(|(n, _)| n == name).map(|(_, v)| *v);
            self.mapper.update(&configs, lookup, &settings, solo, now, &mut out);
            if let Err(e) = port.send(&out) {
                self.failure = Some(e);
            }
        }
        self.lines = describe(&configs, &channels, solo);
        Ok(OpResult::Channels(channels))
    }

    fn info(&self) -> Option<String> {
        let mut lines = vec![self.status()?];
        lines.extend(self.lines.iter().cloned());
        Some(lines.join("\n"))
    }
}

operator!("channels.midi_out", MidiOut);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midi_port_choice_by_name() {
        let names = vec!["Midi Through:Midi Through Port-0 14:0".to_string(), "Projekt 1".to_string(), "Projekt".to_string()];
        assert_eq!(find_port(&names, "Projekt"), Some(2));
        assert_eq!(find_port(&names, "Projekt "), Some(1));
        assert_eq!(find_port(&names, "Port-0"), Some(0));
        assert_eq!(find_port(&names, "loopMIDI"), None);
        assert_eq!(Wanted::new(1, "  ").name, DEFAULT_NAME);
        assert!(!Wanted::new(1, "x").create);
    }

    #[test]
    fn midi_send_failures_are_reported_after_all_messages_are_tried() {
        let messages = [Message::Control { channel: 0, controller: 20, value: 1 }, Message::Control { channel: 0, controller: 21, value: 2 }];
        let mut tried = 0;
        let result = send_each(&messages, |bytes| {
            tried += 1;
            assert!(!bytes.is_empty());
            if tried == 1 { Err("port gone") } else { Ok(()) }
        });
        assert_eq!(tried, 2, "the second message is sent too");
        let error = result.expect_err("the first failure is reported");
        assert!(error.contains("port gone"), "{error}");
        assert!(send_each(&messages, |_| Ok::<(), String>(())).is_ok());
    }

    #[test]
    fn midi_out_definition_matches_the_rows() {
        let def = projekt_graph::registry().get("channels.midi_out").expect("registered");
        for n in 1..=ROWS {
            for field in ["enabled", "channel", "type", "number", "midi_channel", "min", "max", "curve", "velocity", "velocity_channel"] {
                assert!(def.param(&format!("m{n}_{field}")).is_some(), "m{n}_{field}");
            }
        }
        assert!(def.param(&format!("m{}_channel", ROWS + 1)).is_none());
        assert_eq!(def.param("m1_type").unwrap().choices.len(), MessageType::COUNT);
        assert_eq!(def.param("m1_curve").unwrap().choices.len(), Curve::COUNT);
    }

    /// Needs the ALSA sequencer (`/dev/snd/seq`): run with
    /// `cargo test -p projekt-engine --lib midi -- --ignored`.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "opens a virtual port in the ALSA sequencer"]
    fn midi_virtual_port_is_visible_and_receives() {
        use std::sync::mpsc;

        use midir::{Ignore, MidiInput};

        let name = "Projekt test";
        let mut port = Port::open(&Wanted { create: true, name: name.into() }).unwrap().expect("virtual port");
        let mut input = MidiInput::new("projekt-test-in").unwrap();
        input.ignore(Ignore::None);
        let ports = input.ports();
        let names: Vec<String> = ports.iter().map(|p| input.port_name(p).unwrap_or_default()).collect();
        let index = find_port(&names, name).unwrap_or_else(|| panic!("{name} not listed in {names:?}"));
        let (tx, rx) = mpsc::channel();
        let _connection = input
            .connect(&ports[index], "in", move |_, bytes, _| drop(tx.send(bytes.to_vec())), ())
            .unwrap();
        port.send(&[Message::Control { channel: 0, controller: 20, value: 99 }]).expect("sent");
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), vec![0xB0, 20, 99]);
    }
}
