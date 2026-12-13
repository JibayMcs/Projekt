//! MIDI triggers of the widgets that fire an action (preset pads, GO, back), and their learning.
//!
//! The controls of a parameter use the MIDI Learn of the parameter itself (a binding to a
//! `channels.midi_in` node, see `crate::midi_learn`); a pad has no parameter, so it keeps a
//! [`MidiTrigger`] in the panel. The listener of the devices only reports a note on or a
//! controller move, never the value: a trigger fires on each such message, which for a note is
//! exactly the rising edge. A controller sending a burst (a knob turned) is thinned by [`DEBOUNCE`].

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use projekt_engine::{MidiControl, MidiHeard, MidiListener};
use projekt_graph::{Graph, MidiKind, MidiTrigger, PanelId, Widget, WidgetId, WidgetKind};

/// Shortest time between two firings of the same widget.
pub const DEBOUNCE: Duration = Duration::from_millis(250);

/// True if the widget fires an action (a pad or GO / back), which a MIDI trigger drives.
pub fn is_trigger_widget(kind: WidgetKind) -> bool {
    matches!(kind, WidgetKind::PresetPad | WidgetKind::CueGo | WidgetKind::CueBack)
}

/// True if `heard` is the message `trigger` listens to.
pub fn matches(trigger: &MidiTrigger, heard: &MidiHeard) -> bool {
    let (kind, number) = match heard.control {
        MidiControl::Cc(n) => (MidiKind::Cc, n),
        MidiControl::Note(n) => (MidiKind::Note, n),
    };
    trigger.channel == heard.channel
        && trigger.kind == kind
        && trigger.number == number
        && trigger.device.as_ref().is_none_or(|d| *d == heard.device)
}

/// The trigger a learned message gives: bound to the device that sent it.
pub fn trigger_from(heard: &MidiHeard) -> MidiTrigger {
    let (kind, number) = match heard.control {
        MidiControl::Cc(n) => (MidiKind::Cc, n),
        MidiControl::Note(n) => (MidiKind::Note, n),
    };
    MidiTrigger { device: Some(heard.device.clone()), channel: heard.channel, kind, number }
}

/// Text of a trigger for the interface ("Note 36", "CC 21 (ch. 3)" with the channel when it is not 1).
pub fn describe(trigger: &MidiTrigger) -> String {
    let what = match trigger.kind {
        MidiKind::Cc => format!("CC {}", trigger.number),
        MidiKind::Note => format!("Note {}", trigger.number),
    };
    if trigger.channel == 1 { what } else { format!("{what} (ch. {})", trigger.channel) }
}

/// Widgets (panel, widget) whose trigger matches `heard`, in panel order.
pub fn fired_by(g: &Graph, heard: &MidiHeard) -> Vec<(PanelId, WidgetId)> {
    g.panels()
        .iter()
        .flat_map(|p| p.widgets.iter().map(move |w| (p.id, w)))
        .filter(|(_, w)| is_trigger_widget(w.kind) && w.midi.as_ref().is_some_and(|t| matches(t, heard)))
        .map(|(p, w)| (p, w.id))
        .collect()
}

/// True if a widget of the project has a trigger to listen to.
pub fn any_trigger(g: &Graph) -> bool {
    g.panels().iter().flat_map(|p| &p.widgets).any(|w: &Widget| is_trigger_widget(w.kind) && w.midi.is_some())
}

/// Listener of the MIDI devices for the triggers and their learning.
#[derive(Default)]
pub struct Triggers {
    listener: Option<MidiListener>,
    rx: Option<Receiver<MidiHeard>>,
    /// Widget waiting for the next control to be taught.
    pub learning: Option<(PanelId, WidgetId)>,
    last: HashMap<WidgetId, Instant>,
    /// Keep listening even when nothing needs the messages (the performance view's indicator).
    pub monitor: bool,
    /// Instant of the last message heard.
    pub last_heard: Option<Instant>,
}

impl Triggers {
    /// Starts waiting for the next control to teach it to a widget (re-lists the devices).
    pub fn learn(&mut self, panel: PanelId, widget: WidgetId, wake: impl Fn() + Send + Clone + 'static) {
        self.learning = Some((panel, widget));
        self.listen(wake);
    }

    pub fn cancel_learning(&mut self) {
        self.learning = None;
    }

    fn listen(&mut self, wake: impl Fn() + Send + Clone + 'static) {
        let (tx, rx) = channel();
        self.listener = Some(projekt_engine::midi_listen(move |heard| {
            let _ = tx.send(heard);
            wake();
        }));
        self.rx = Some(rx);
    }

    /// Keeps the listener alive only while it is useful (a trigger exists or one is learned).
    pub fn sync(&mut self, graph: &Graph, wake: impl Fn() + Send + Clone + 'static) {
        let wanted = self.monitor || self.learning.is_some() || any_trigger(graph);
        match (wanted, self.listener.is_some()) {
            (true, false) => self.listen(wake),
            (false, true) => {
                self.listener = None;
                self.rx = None;
            }
            _ => {}
        }
    }

    /// What the devices sent since the last call.
    pub fn heard(&mut self) -> Vec<MidiHeard> {
        let heard: Vec<MidiHeard> = self.rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        if !heard.is_empty() {
            self.last_heard = Some(Instant::now());
        }
        heard
    }

    /// True if `widget` may fire at `now` (not fired less than [`DEBOUNCE`] ago); records the firing.
    pub fn allow(&mut self, widget: WidgetId, now: Instant) -> bool {
        if self.last.get(&widget).is_some_and(|t| now.duration_since(*t) < DEBOUNCE) {
            return false;
        }
        self.last.insert(widget, now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Command, History, Panel};

    fn heard(device: &str, channel: u8, control: MidiControl) -> MidiHeard {
        MidiHeard { device: device.into(), channel, control }
    }

    fn trigger(device: Option<&str>, channel: u8, kind: MidiKind, number: u8) -> MidiTrigger {
        MidiTrigger { device: device.map(Into::into), channel, kind, number }
    }

    #[test]
    fn a_trigger_matches_its_message_only() {
        let t = trigger(Some("Pad"), 10, MidiKind::Note, 36);
        assert!(matches(&t, &heard("Pad", 10, MidiControl::Note(36))));
        assert!(!matches(&t, &heard("Pad", 10, MidiControl::Note(37))), "other note");
        assert!(!matches(&t, &heard("Pad", 10, MidiControl::Cc(36))), "a controller is not a note");
        assert!(!matches(&t, &heard("Pad", 1, MidiControl::Note(36))), "other channel");
        assert!(!matches(&t, &heard("Other", 10, MidiControl::Note(36))), "other device");
        let any = trigger(None, 1, MidiKind::Cc, 7);
        assert!(matches(&any, &heard("Whatever", 1, MidiControl::Cc(7))), "no device: any device");
    }

    #[test]
    fn learning_gives_a_trigger_that_matches_the_same_message() {
        let h = heard("Launchpad", 3, MidiControl::Cc(21));
        let t = trigger_from(&h);
        assert_eq!(t, trigger(Some("Launchpad"), 3, MidiKind::Cc, 21));
        assert!(matches(&t, &h));
        assert_eq!(describe(&t), "CC 21 (ch. 3)");
        assert_eq!(describe(&trigger(None, 1, MidiKind::Note, 60)), "Note 60");
    }

    #[test]
    fn a_message_fires_the_pads_that_listen_to_it() {
        let mut h = History::new(Graph::new());
        h.apply(Command::AddPanel { panel: Panel::new("A", 4) }).unwrap();
        let mut pad = Widget::new(WidgetKind::PresetPad, [0, 0]);
        pad.midi = Some(trigger(None, 1, MidiKind::Note, 36));
        let mut go = Widget::new(WidgetKind::CueGo, [1, 0]);
        go.midi = Some(trigger(None, 1, MidiKind::Note, 36));
        let mut other = Widget::new(WidgetKind::PresetPad, [2, 0]);
        other.midi = Some(trigger(None, 1, MidiKind::Note, 40));
        // A fader has no trigger of its own: its MIDI goes through the binding of its parameter.
        let mut fader = Widget::new(WidgetKind::Fader, [3, 0]);
        fader.midi = Some(trigger(None, 1, MidiKind::Note, 36));
        for w in [pad, go, other, fader] {
            h.apply(Command::AddWidget { panel: PanelId(1), widget: w }).unwrap();
        }
        let fired = fired_by(h.graph(), &heard("X", 1, MidiControl::Note(36)));
        assert_eq!(fired, vec![(PanelId(1), WidgetId(1)), (PanelId(1), WidgetId(2))]);
        assert!(fired_by(h.graph(), &heard("X", 1, MidiControl::Note(1))).is_empty());
        assert!(any_trigger(h.graph()));
        assert!(!any_trigger(&Graph::new()));
    }

    #[test]
    fn a_widget_cannot_fire_twice_within_the_debounce() {
        let mut t = Triggers::default();
        let now = Instant::now();
        assert!(t.allow(WidgetId(1), now));
        assert!(!t.allow(WidgetId(1), now + Duration::from_millis(10)));
        assert!(t.allow(WidgetId(2), now + Duration::from_millis(10)), "another widget");
        assert!(t.allow(WidgetId(1), now + DEBOUNCE));
    }
}
