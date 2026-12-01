//! Diagnostics for the source of an `audio.analysis` node set to the Device source: captured level
//! (level meter) and an alert when the device has been open with no sound for a few seconds.
//! The alert is an invitation to check, not a verdict: an output with no music stays silent
//! without any fault (for example an external sound card whose music goes elsewhere).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use egui::{Color32, Rect, Vec2};
use projekt_graph::{NodeId, ParamValue};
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

/// True if the `audio.analysis` node reads a file. A missing parameter means the default (device).
pub fn mode_file(source: Option<&ParamValue>) -> bool {
    matches!(source, Some(ParamValue::Int(v)) if *v == SOURCE_FILE)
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

/// Message of the "no sound" alert for the device `device`.
pub fn message_alert(device: &str) -> String {
    t!("audio.diagnostics.no_sound", seconds = DELAY_ALERT.as_secs(), device = name_source(device))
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
    painter.rect_filled(rect, 2.0, Color32::from_black_alpha(110));
    let n = level.clamp(0.0, 1.0);
    if n > 0.0 {
        let color = if n > 0.9 { theme::ERROR } else { theme::ACCENT };
        let bar = Rect::from_min_max(rect.min, egui::pos2(rect.min.x + rect.width() * n, rect.max.y));
        painter.rect_filled(bar, 2.0, color);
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
            message_alert("output: Speakers (UMC404HD)"),
            "aucun son capté depuis 4 s sur sortie : Speakers (UMC404HD) ; si de la musique joue, vérifiez qu'elle part vers ce périphérique"
        );
        // The system output is also covered: this is the case of the Windows tester.
        assert!(message_alert("system output").contains("sur sortie système ;"));
        assert!(message_alert("").contains("entrée par défaut du système"));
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
