//! `ableton.control`: sends the channels of its input to the Projekt Link Control plugin of an
//! Ableton slot, through the mapping rows of `channels.midi_out` (see [`crate::midi_map`]), and
//! passes them through to its output. The plugin plays them as MIDI on its track; another
//! track takes them with its "MIDI From" input (contract: docs/projekt-link.md, version 5).
//!
//! The messages go over Projekt Link ([`projekt_link::ControlSender`], non-blocking UDP), so
//! there is no MIDI port. Without Projekt Link (headless, export, tests) the node is inert and
//! says so; while the plugin of the slot is absent nothing advances, and every value is sent
//! again when it connects. No stuck notes: the held notes are released, followed by "All Notes
//! Off" and a `panic`, when the slot changes and when the operator is dropped; the plugin itself
//! releases its notes when Projekt goes silent.

use std::time::Instant;

use projekt_link::{ControlMessage, ControlSender};

use super::channels_midi_out::{describe, rows, settings};
use crate::ableton::slot;
use crate::midi_map::{MappingConfig, Message, MidiMapper, Settings};
use crate::{Context, OpResult, Operator, Params, operator};

/// What the plugin of the slot receives for a MIDI message.
fn control_message(m: Message) -> ControlMessage {
    match m {
        Message::NoteOn { channel, note, velocity } => ControlMessage::Note { channel, note, velocity },
        Message::NoteOff { channel, note } => ControlMessage::Note { channel, note, velocity: 0 },
        Message::Control { channel, controller, value } => ControlMessage::Cc { channel, controller, value },
        Message::PitchBend { channel, value } => ControlMessage::Bend { channel, value },
        Message::Pressure { channel, value } => ControlMessage::Pressure { channel, value },
        Message::Program { channel, program } => ControlMessage::Program { channel, program },
    }
}

/// Connection state shown by the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Link {
    /// Not evaluated yet.
    #[default]
    Unknown,
    /// Projekt Link is not running (headless, tests, port taken).
    Absent,
    /// Offline rendering: nothing is sent.
    Offline,
    Waiting(u8),
    Connected(u8),
}

/// The pure part of the node, without the evaluation context.
#[derive(Default)]
struct Driver {
    /// Plugin the mapper state belongs to: the messages sent so far went there.
    target: Option<(ControlSender, u8)>,
    mapper: MidiMapper,
    link: Link,
}

impl Driver {
    /// Releases the notes of the current plugin (if it is still connected) and forgets it.
    fn close(&mut self, now: Instant) {
        if let Some((sender, slot)) = self.target.take() {
            let mut out = Vec::new();
            self.mapper.panic(&mut out);
            let mut messages: Vec<ControlMessage> = out.into_iter().map(control_message).collect();
            messages.push(ControlMessage::Panic);
            // A plugin that is gone has released its notes itself.
            let _ = sender.send_at(slot, &messages, now);
        }
        self.mapper.reset();
    }

    /// One frame: `sender` is `None` without Projekt Link, `connected` tells whether the plugin
    /// of `slot` announced itself recently.
    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        sender: Option<&ControlSender>,
        slot: u8,
        connected: bool,
        configs: &[MappingConfig],
        lookup: impl Fn(&str) -> Option<f32>,
        settings: &Settings,
        solo: usize,
        now: Instant,
    ) {
        let same = |t: &(ControlSender, u8)| sender == Some(&t.0) && t.1 == slot;
        if self.target.as_ref().is_some_and(|t| !same(t)) {
            self.close(now);
        }
        let Some(sender) = sender else {
            self.link = Link::Absent;
            return;
        };
        if !connected {
            // The plugin is gone: nothing to release, everything is sent again when it is back.
            self.target = None;
            self.mapper.reset();
            self.link = Link::Waiting(slot);
            return;
        }
        if self.target.is_none() {
            self.target = Some((sender.clone(), slot));
            self.mapper.reset();
        }
        self.link = Link::Connected(slot);
        let mut out = Vec::new();
        self.mapper.update(configs, lookup, settings, solo, now, &mut out);
        if !out.is_empty() {
            let messages: Vec<ControlMessage> = out.into_iter().map(control_message).collect();
            let _ = sender.send_at(slot, &messages, now);
        }
    }

    fn status(&self) -> Option<String> {
        Some(match self.link {
            Link::Unknown => return None,
            Link::Absent => projekt_i18n::t!("node.ableton.control.info.absent"),
            Link::Offline => projekt_i18n::t!("node.ableton.control.info.offline"),
            Link::Waiting(slot) => projekt_i18n::t!("node.ableton.control.info.waiting", slot = slot),
            Link::Connected(slot) => projekt_i18n::t!("node.ableton.control.info.connected", slot = slot),
        })
    }
}

#[derive(Default)]
struct AbletonControl {
    driver: Driver,
    lines: Vec<String>,
}

impl Drop for AbletonControl {
    fn drop(&mut self) {
        self.driver.close(Instant::now());
    }
}

impl Operator for AbletonControl {
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }

    /// Not ready while a note end, a delayed value or a wiggle is due.
    fn ready(&self) -> bool {
        self.driver.target.is_none() || !self.driver.mapper.busy()
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let channels = ctx.channels("input").to_vec();
        let now = ctx.now();
        if ctx.offline() {
            self.driver.close(now);
            self.driver.link = Link::Offline;
            self.lines.clear();
            return Ok(OpResult::Channels(channels));
        }
        let slot = slot(&ctx.params);
        let sender = ctx.ableton.and_then(|s| s.control());
        let connected = ctx.ableton.is_some_and(|s| s.control_connected(slot));
        let configs = rows(&ctx.params);
        let (settings, solo) = settings(&ctx.params);
        let lookup = |name: &str| channels.iter().find(|(n, _)| n == name).map(|(_, v)| *v);
        self.driver.step(sender, slot, connected, &configs, lookup, &settings, solo, now);
        self.lines = describe(&configs, &channels, solo);
        Ok(OpResult::Channels(channels))
    }

    fn info(&self) -> Option<String> {
        let mut lines = vec![self.driver.status()?];
        lines.extend(self.lines.iter().cloned());
        Some(lines.join("\n"))
    }
}

operator!("ableton.control", AbletonControl);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi_map::MessageType;
    use projekt_link::ALL_NOTES_OFF;
    use projekt_link_core::osc::decode_control_message;
    use std::net::UdpSocket;
    use std::time::Duration;

    /// A fake Control plugin registered on `slot`.
    fn plugin(sender: &ControlSender, slot: u8) -> UdpSocket {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        s.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
        sender.register(slot, s.local_addr().unwrap(), "0.1.0", Instant::now());
        s
    }

    fn received(s: &UdpSocket) -> Vec<(u8, ControlMessage)> {
        let mut out = Vec::new();
        let mut b = [0u8; 128];
        while let Ok(n) = s.recv(&mut b) {
            out.extend(decode_control_message(&b[..n]));
            s.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
        }
        s.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
        out
    }

    fn row(kind: MessageType, number: u8) -> MappingConfig {
        MappingConfig { source: "a".into(), kind, number, ..MappingConfig::default() }
    }

    #[test]
    fn ableton_control_sends_to_the_plugin_of_the_slot() {
        let sender = ControlSender::new();
        let p2 = plugin(&sender, 2);
        let p3 = plugin(&sender, 3);
        let configs = [row(MessageType::Control7, 20), row(MessageType::NoteGate, 60)];
        let s = Settings::default();
        let mut d = Driver::default();
        let t = Instant::now();
        d.step(Some(&sender), 2, true, &configs, |_| Some(1.0), &s, 0, t);
        assert_eq!(d.link, Link::Connected(2));
        let on = ControlMessage::Note { channel: 0, note: 60, velocity: 100 };
        assert_eq!(received(&p2), vec![(2, ControlMessage::Cc { channel: 0, controller: 20, value: 127 }), (2, on)]);
        // Slot change: the old plugin gets its notes released, the new one every value.
        d.step(Some(&sender), 3, true, &configs, |_| Some(1.0), &s, 0, t + Duration::from_millis(20));
        let off = ControlMessage::Note { channel: 0, note: 60, velocity: 0 };
        let all = ControlMessage::Cc { channel: 0, controller: ALL_NOTES_OFF, value: 0 };
        assert_eq!(received(&p2), vec![(2, off), (2, all), (2, ControlMessage::Panic)]);
        assert_eq!(received(&p3).len(), 2);
        // Dropping the node releases the notes.
        let mut op = AbletonControl { driver: d, lines: Vec::new() };
        assert!(op.driver.target.is_some());
        drop(std::mem::take(&mut op));
        assert_eq!(received(&p3), vec![(3, off), (3, all), (3, ControlMessage::Panic)]);
    }

    #[test]
    fn ableton_control_waits_for_the_plugin_and_is_inert_without_link() {
        let configs = [row(MessageType::Control7, 20)];
        let s = Settings::default();
        let t = Instant::now();
        let mut d = Driver::default();
        assert_eq!(d.status(), None);
        d.step(None, 1, false, &configs, |_| Some(0.5), &s, 0, t);
        assert_eq!(d.link, Link::Absent);
        assert!(d.status().is_some_and(|s| !s.is_empty()));
        let sender = ControlSender::new();
        d.step(Some(&sender), 4, false, &configs, |_| Some(0.5), &s, 0, t);
        assert_eq!(d.link, Link::Waiting(4));
        assert!(d.target.is_none());
        // The plugin connects: the current value is sent.
        let p = plugin(&sender, 4);
        d.step(Some(&sender), 4, true, &configs, |_| Some(0.5), &s, 0, t);
        assert_eq!(received(&p), vec![(4, ControlMessage::Cc { channel: 0, controller: 20, value: 64 })]);
        // It disappears then comes back: the value is sent again.
        d.step(Some(&sender), 4, false, &configs, |_| Some(0.5), &s, 0, t);
        d.step(Some(&sender), 4, true, &configs, |_| Some(0.5), &s, 0, t + Duration::from_secs(1));
        assert_eq!(received(&p).len(), 1);
    }

    #[test]
    fn ableton_control_definition_matches_the_rows() {
        let def = projekt_graph::registry().get("ableton.control").expect("registered");
        assert_eq!(def.category, projekt_i18n::t!("category.ableton"));
        assert_eq!(def.label, projekt_i18n::t!("node.ableton.control.label"));
        assert!(def.param("slot").is_some());
        for n in 1..=super::super::channels_midi_out::ROWS {
            for field in ["enabled", "channel", "type", "number", "midi_channel", "min", "max", "curve", "velocity", "velocity_channel"] {
                assert!(def.param(&format!("m{n}_{field}")).is_some(), "m{n}_{field}");
            }
        }
    }

    /// Through the engine, without Projekt Link: the input is passed through, nothing is sent.
    #[test]
    fn ableton_control_headless_passes_through() {
        use crate::tests::*;
        use projekt_graph::{Graph, History, ParamValue};
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("a = 0.5".into()));
        let n = add_node(&mut g, "ableton.control");
        link(&mut g, c, n, "input");
        param(&mut g, n, "m1_channel", ParamValue::Text("a".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.channels(n), [("a".to_string(), 0.5)]);
        let info = e.info(n).unwrap_or_default();
        assert!(info.contains(&projekt_i18n::t!("node.ableton.control.info.absent")), "{info}");
    }
}
