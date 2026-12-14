//! Diagnostics for the source of an `audio.analysis` node set to the Device source: captured level
//! (level meter) and an alert when the device has been open with no sound for a few seconds.
//! The alert is an invitation to check, not a verdict: an output with no music stays silent
//! without any fault (for example an external sound card whose music goes elsewhere).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use egui::{Rect, Vec2};
use projekt_graph::{Ableton, NodeId, ParamValue};
use projekt_link::LinkSnapshot;
use projekt_i18n::t;

use crate::theme;

/// Captured level below which the device is considered silent.
pub const THRESHOLD_SILENCE: f32 = 0.001;

/// Time without sound, with the device open, before the alert is shown.
pub const DELAY_ALERT: Duration = Duration::from_secs(4);

/// Value of the `source` parameter of an `audio.analysis`: device (default, existing projects).
pub const SOURCE_DEVICE: i32 = 0;

/// Value of the `source` parameter of an `audio.analysis`: file.
pub const SOURCE_FILE: i32 = 1;

/// Value of the `source` parameter of an `audio.analysis`: the analysis sent by Projekt Link FX.
pub const SOURCE_LINK: i32 = 2;

/// True if the `audio.analysis` node reads a file. A missing parameter means the default (device).
pub fn mode_file(source: Option<&ParamValue>) -> bool {
    matches!(source, Some(ParamValue::Int(v)) if *v == SOURCE_FILE)
}

/// True if the `audio.analysis` node reads the analysis of Projekt Link FX (Ableton source).
pub fn mode_link(source: Option<&ParamValue>) -> bool {
    matches!(source, Some(ParamValue::Int(v)) if *v == SOURCE_LINK)
}

/// True if Ableton is connected through Projekt Link right now (a plugin said hello less than
/// 5 s ago, or sends its analysis).
pub fn ableton_detected(snapshot: Option<&LinkSnapshot>) -> bool {
    snapshot.is_some_and(|s| !s.seen_slots().is_empty())
}

/// Slots offered in the Ableton group of the "Audio source" list: the slots seen, named after
/// the project's slot table when it names them, with the kind of plugin when it is not the FX.
pub fn ableton_slots(snapshot: Option<&LinkSnapshot>, table: &Ableton) -> Vec<(u8, String)> {
    let Some(s) = snapshot else { return Vec::new() };
    s.seen_slots()
        .into_iter()
        .map(|n| {
            let kind = s.slot(n).map(|x| x.kind.clone()).unwrap_or_default();
            (n, slot_label(n, table.slot_name(n), &kind, s.analysis(n).is_some()))
        })
        .collect()
}

/// Text of a slot in the list: "Ableton, slot 3 : Basse", with a remark when the plugin of the
/// slot sends no analysis (Notes or Master, an older plugin, or the analysis off).
pub fn slot_label(slot: u8, name: Option<&str>, kind: &str, analysis: bool) -> String {
    let base = match name {
        Some(name) => t!("audio.source.ableton_slot_named", slot = slot, name = name),
        None => t!("audio.source.ableton_slot", slot = slot),
    };
    if analysis || kind.is_empty() { base } else { t!("audio.source.ableton_slot_no_analysis", base = base, kind = kind) }
}

/// Text shown for a device name. The projects store the system output and the specific outputs in
/// English (`system output`, `output: <name>`): they are translated here, for the interface only.
pub fn device_label(device: &str) -> String {
    if device == projekt_audio::SYSTEM_OUTPUT {
        t!("audio.device.system_output")
    } else if let Some(output) = device.strip_prefix(projekt_audio::OUTPUT_PREFIX) {
        t!("audio.device.output", name = output)
    } else {
        device.to_string()
    }
}

/// Name shown for a device source (empty: the system default input).
pub fn name_source(device: &str) -> String {
    if device.is_empty() { theme::label_of("audio.diagnostics.default_input").to_string() } else { device_label(device) }
}

/// Message of the "no sound" alert for the device `device`. When Ableton is connected through
/// Projekt Link (`ableton`), it also offers the Ableton source: with an ASIO driver, the loopback
/// capture never hears Ableton.
pub fn message_alert(device: &str, ableton: bool) -> String {
    let message = t!("audio.diagnostics.no_sound", seconds = DELAY_ALERT.as_secs(), device = name_source(device));
    if ableton { t!("audio.diagnostics.no_sound_ableton", message = message) } else { message }
}

/// Since when each node has been capturing from an open device without sound.
#[derive(Default)]
pub struct Silences {
    from: BTreeMap<NodeId, Instant>,
}

impl Silences {
    /// Updates a node for the current frame. `level`: RMS level captured before gain, `None`
    /// if the node's device is not open. A node that is not silent restarts from zero.
    pub fn follow(&mut self, n: NodeId, level: Option<f32>, now: Instant) {
        match level {
            Some(v) if v < THRESHOLD_SILENCE => {
                self.from.entry(n).or_insert(now);
            }
            _ => {
                self.from.remove(&n);
            }
        }
    }

    /// True if the node has captured no sound for at least [`DELAY_ALERT`].
    pub fn alert(&self, n: NodeId, now: Instant) -> bool {
        self.from.get(&n).is_some_and(|t| now.saturating_duration_since(*t) >= DELAY_ALERT)
    }

    /// Forgets nodes absent from `alive` (removed from the graph).
    pub fn keep(&mut self, alive: &[NodeId]) {
        self.from.retain(|n, _| alive.contains(n));
    }
}

/// Horizontal level meter of `width` points by `thickness`: filled bar proportional to
/// `level` (0 to 1), red near saturation.
pub fn level_meter(ui: &mut egui::Ui, width: f32, level: f32, thickness: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, thickness), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_SMALL, theme::BACKGROUND_HOLLOW);
    let n = level.clamp(0.0, 1.0);
    if n > 0.0 {
        let color = if n > 0.9 { theme::ERROR } else { theme::ACCENT };
        let bar = Rect::from_min_max(rect.min, egui::pos2(rect.min.x + rect.width() * n, rect.max.y));
        painter.rect_filled(bar, theme::RADIUS_SMALL, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_alert_waits_for_the_delay_without_sound() {
        let mut s = Silences::default();
        let n = NodeId(7);
        let t0 = Instant::now();
        s.follow(n, Some(0.0), t0);
        assert!(!s.alert(n, t0 + DELAY_ALERT - Duration::from_millis(1)));
        assert!(s.alert(n, t0 + DELAY_ALERT));
    }

    #[test]
    fn a_sound_or_a_closed_input_resets_the_counter() {
        let mut s = Silences::default();
        let n = NodeId(3);
        let t0 = Instant::now();
        s.follow(n, Some(0.0), t0);
        s.follow(n, Some(0.5), t0 + Duration::from_secs(10));
        assert!(!s.alert(n, t0 + Duration::from_secs(20)), "sound present: no alert");
        s.follow(n, None, t0 + Duration::from_secs(20));
        s.follow(n, Some(0.0), t0 + Duration::from_secs(21));
        assert!(!s.alert(n, t0 + Duration::from_secs(22)), "counter restarted on open");
    }

    #[test]
    fn file_mode_follows_the_source_parameter() {
        assert!(mode_file(Some(&ParamValue::Int(1))));
        assert!(!mode_file(Some(&ParamValue::Int(0))));
        assert!(!mode_file(None), "old project: device");
    }

    #[test]
    fn the_message_names_the_source_without_blaming() {
        assert_eq!(
            message_alert("output: Speakers (UMC404HD)", false),
            "aucun son capté depuis 4 s sur sortie : Speakers (UMC404HD) ; si de la musique joue, vérifiez qu'elle part vers ce périphérique"
        );
        // The system output is also covered: this is the case of the Windows tester.
        assert!(message_alert("system output", false).contains("sur sortie système ;"));
        assert!(message_alert("", false).contains("entrée par défaut du système"));
        assert!(!message_alert("system output", false).contains("Ableton"));
    }

    #[test]
    fn with_ableton_connected_the_message_offers_the_ableton_source() {
        let m = message_alert("system output", true);
        assert!(m.starts_with("aucun son capté depuis 4 s sur sortie système ;"), "{m}");
        assert!(m.contains("« Ableton (Projekt Link) »") && m.contains("ASIO"), "{m}");
    }

    #[test]
    fn ableton_detection_and_slots_offered() {
        use projekt_link_core::{Event, osc::Incoming};
        let t0 = Instant::now();
        let mut state = projekt_link::LinkState::default();
        assert!(!ableton_detected(None));
        assert!(!ableton_detected(Some(&LinkSnapshot { state: state.clone(), at: t0 })));
        state.apply(&Incoming::Hello { slot: 1, kind: "notes".into(), version: "0.1.0".into() }, t0);
        state.apply(&Incoming::Event(Event::Analysis { slot: 3, values: [0.0; 7] }), t0);
        let snapshot = LinkSnapshot { state, at: t0 };
        assert!(ableton_detected(Some(&snapshot)));
        let mut table = Ableton::default();
        table.slot_names.insert(3, "Basse".into());
        let slots = ableton_slots(Some(&snapshot), &table);
        assert_eq!(slots.iter().map(|(n, _)| *n).collect::<Vec<_>>(), vec![1, 3]);
        assert_eq!(slots[1].1, "Ableton, slot 3 : Basse");
        assert!(slots[0].1.starts_with("Ableton, slot 1") && slots[0].1.contains("notes"), "{}", slots[0].1);
    }

    #[test]
    fn link_mode_follows_the_source_parameter() {
        assert!(mode_link(Some(&ParamValue::Int(2))));
        assert!(!mode_link(Some(&ParamValue::Int(1))));
        assert!(!mode_link(None));
        assert!(!mode_file(Some(&ParamValue::Int(2))));
    }

    #[test]
    fn only_a_level_below_the_threshold_triggers_silence() {
        // The level is the one captured before gain: a present sound does not raise the alert, and `None`
        // (nothing open) never arms it.
        let mut s = Silences::default();
        let n = NodeId(11);
        let t0 = Instant::now();
        s.follow(n, None, t0);
        assert!(!s.alert(n, t0 + DELAY_ALERT * 2));
        s.follow(n, Some(THRESHOLD_SILENCE), t0);
        assert!(!s.alert(n, t0 + DELAY_ALERT * 2), "at the threshold: no silence");
        s.follow(n, Some(THRESHOLD_SILENCE / 2.0), t0);
        assert!(s.alert(n, t0 + DELAY_ALERT));
    }
}
