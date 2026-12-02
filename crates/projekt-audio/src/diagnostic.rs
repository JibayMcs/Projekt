//! Audio diagnostics written to the journal (through the `log` facade, target [`TARGET`]): hosts,
//! devices and their formats, level watch of an open capture, rate-limited xrun lines.
//!
//! The text builders are pure (no device needed) so that the line formats are tested on a
//! simulated device list.

use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait};

/// Target of every audio line of the journal: the application keeps these lines apart, for the
/// "copy the audio diagnostic" command.
pub const TARGET: &str = "audio";

/// Delay between two level reports of an open capture.
pub const REPORT_EVERY: Duration = Duration::from_secs(10);

/// Minimum delay between two journal lines about xruns of the same stream.
pub const XRUN_LOG_EVERY: Duration = Duration::from_secs(5);

/// Peak below which a block counts as digital silence.
const SILENCE_PEAK: f32 = 1e-6;

/// Longest wait of [`inventory`] for a first enumeration of the sources, when none is cached yet.
const SOURCES_WAIT: Duration = Duration::from_millis(500);

/// Warning written when an open loopback capture only receives digital silence.
pub const ASIO_WARNING: &str = "the stream is open but only digital silence has been received for more than 10 s \
from a loopback source: the sound may be sent to the sound card by an ASIO driver (Ableton, DAW) that bypasses \
the Windows mixer, so the loopback cannot see it; listen to an input of the card linked to an output by a cable, \
or use the Ableton source (Projekt Link)";

/// Direction of a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Input,
    Output,
}

/// A device as listed in the journal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceLine {
    pub host: String,
    pub direction: Direction,
    pub name: String,
    /// Default format ("48000 Hz, 2 ch, F32"), `None` if the device does not give one.
    pub format: Option<String>,
    pub is_default: bool,
}

/// Format as written in the journal: "48000 Hz, 2 ch, F32".
pub fn format_text(sample_rate: u32, channels: u16, sample_format: &str) -> String {
    format!("{sample_rate} Hz, {channels} ch, {sample_format}")
}

/// Journal line of a device.
pub fn device_line(d: &DeviceLine) -> String {
    let direction = match d.direction {
        Direction::Input => "input",
        Direction::Output => "output",
    };
    format!(
        "device host={} {direction} name=\"{}\" default_format={} default_device={}",
        d.host,
        d.name,
        d.format.as_deref().unwrap_or("unknown"),
        if d.is_default { "yes" } else { "no" },
    )
}

/// Journal lines of the hosts and devices: `hosts` as `(name, is_default)`, then each device.
pub fn inventory_lines(hosts: &[(String, bool)], devices: &[DeviceLine], sources: &[String]) -> Vec<String> {
    let names: Vec<String> =
        hosts.iter().map(|(n, d)| if *d { format!("{n} (default)") } else { n.clone() }).collect();
    let mut lines = vec![format!("audio hosts available: {}", if names.is_empty() { "none".into() } else { names.join(", ") })];
    lines.extend(devices.iter().map(device_line));
    if let Some(d) = devices.iter().find(|d| d.direction == Direction::Output && d.is_default) {
        lines.push(format!(
            "system default output: \"{}\" ({}) format={}",
            d.name,
            d.host,
            d.format.as_deref().unwrap_or("unknown")
        ));
    } else {
        lines.push("system default output: none".into());
    }
    lines.push(format!(
        "selectable sources: {}",
        sources.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", ")
    ));
    lines
}

fn device_name(d: &cpal::Device) -> String {
    d.description().map(|desc| desc.name().to_string()).unwrap_or_default()
}

fn format_of(config: Result<cpal::SupportedStreamConfig, cpal::Error>) -> Option<String> {
    config.ok().map(|c| format_text(c.sample_rate(), c.channels(), &format!("{:?}", c.sample_format())))
}

/// Lists the hosts and devices of the machine. Can take a while (audio servers answer slowly):
/// only call it from a background thread, never from the interface thread. The selectable sources
/// come from the cache of [`crate::service::devices`], waited for at most [`SOURCES_WAIT`] if no
/// enumeration is known yet.
pub fn inventory() -> Vec<String> {
    let default_id = cpal::default_host().id();
    let mut hosts = Vec::new();
    let mut devices = Vec::new();
    for id in cpal::available_hosts() {
        hosts.push((id.name().to_string(), id == default_id));
        let Ok(host) = cpal::host_from_id(id) else { continue };
        let default_in = host.default_input_device().map(|d| device_name(&d));
        let default_out = host.default_output_device().map(|d| device_name(&d));
        if let Ok(inputs) = host.input_devices() {
            for d in inputs {
                let name = device_name(&d);
                devices.push(DeviceLine {
                    host: id.name().to_string(),
                    direction: Direction::Input,
                    format: format_of(d.default_input_config()),
                    is_default: default_in.as_deref() == Some(name.as_str()),
                    name,
                });
            }
        }
        if let Ok(outputs) = host.output_devices() {
            for d in outputs {
                let name = device_name(&d);
                devices.push(DeviceLine {
                    host: id.name().to_string(),
                    direction: Direction::Output,
                    format: format_of(d.default_output_config()),
                    is_default: default_out.as_deref() == Some(name.as_str()),
                    name,
                });
            }
        }
    }
    // Only the default host's default output is "the" system output.
    let default_name = default_id.name();
    for d in &mut devices {
        if d.host != default_name {
            d.is_default = d.is_default && d.direction == Direction::Input;
        }
    }
    inventory_lines(&hosts, &devices, &crate::service::devices_wait(SOURCES_WAIT))
}

/// Writes the inventory to the journal, in a background thread (never blocks the caller).
pub fn log_inventory() {
    let _ = std::thread::Builder::new().name("projekt-audio-inventory".into()).spawn(|| {
        for line in inventory() {
            log::info!(target: TARGET, "{line}");
        }
    });
}

/// Level watch of an open capture: reports every [`REPORT_EVERY`], and warns when a loopback
/// source only receives digital silence for longer than that.
pub struct LevelWatch {
    loopback: bool,
    window_start: Instant,
    last_sound: Instant,
    warned: bool,
    peak: f32,
    sum_squares: f64,
    samples: u64,
    blocks: u64,
}

impl LevelWatch {
    pub fn new(loopback: bool, now: Instant) -> Self {
        Self { loopback, window_start: now, last_sound: now, warned: false, peak: 0.0, sum_squares: 0.0, samples: 0, blocks: 0 }
    }

    /// Takes a block of mono samples.
    pub fn push(&mut self, block: &[f32], now: Instant) {
        self.blocks += 1;
        let peak = block.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        self.peak = self.peak.max(peak);
        self.sum_squares += block.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>();
        self.samples += block.len() as u64;
        if peak > SILENCE_PEAK {
            self.last_sound = now;
            self.warned = false;
        }
    }

    /// Lines to write now, as `(level, text)`: nothing before the end of the window.
    pub fn tick(&mut self, now: Instant, xruns: u64) -> Vec<(log::Level, String)> {
        if now.saturating_duration_since(self.window_start) < REPORT_EVERY {
            return Vec::new();
        }
        let rms = if self.samples == 0 { 0.0 } else { (self.sum_squares / self.samples as f64).sqrt() };
        let mut lines = vec![(
            log::Level::Info,
            format!("capture level over the last window: blocks={} peak={:.4} rms={:.4} xruns={xruns}", self.blocks, self.peak, rms),
        )];
        let silent_for = now.saturating_duration_since(self.last_sound);
        if self.loopback && silent_for > REPORT_EVERY && !self.warned {
            self.warned = true;
            lines.push((log::Level::Warn, ASIO_WARNING.to_string()));
        }
        self.window_start = now;
        self.peak = 0.0;
        self.sum_squares = 0.0;
        self.samples = 0;
        self.blocks = 0;
        lines
    }
}

/// Rate limiter of the xrun lines of a stream.
pub struct XrunLog {
    last: Option<Instant>,
    skipped: u64,
}

impl XrunLog {
    pub const fn new() -> Self {
        Self { last: None, skipped: 0 }
    }

    /// Text to write for this xrun (`total`: count since the stream opened), or `None` if one was
    /// written less than [`XRUN_LOG_EVERY`] ago.
    pub fn line(&mut self, now: Instant, total: u64) -> Option<String> {
        if self.last.is_some_and(|t| now.saturating_duration_since(t) < XRUN_LOG_EVERY) {
            self.skipped += 1;
            return None;
        }
        self.last = Some(now);
        let skipped = std::mem::take(&mut self.skipped);
        Some(format!("stream xrun (buffer underrun or overrun), not fatal, the stream stays open: total={total} since_last_line={}", skipped + 1))
    }
}

impl Default for XrunLog {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn umc() -> Vec<DeviceLine> {
        vec![
            DeviceLine {
                host: "WASAPI".into(),
                direction: Direction::Output,
                name: "OUT 1-2 (BEHRINGER UMC 404HD 192k)".into(),
                format: Some(format_text(48000, 2, "F32")),
                is_default: true,
            },
            DeviceLine {
                host: "WASAPI".into(),
                direction: Direction::Input,
                name: "IN 1-2 (BEHRINGER UMC 404HD 192k)".into(),
                format: Some(format_text(48000, 4, "I16")),
                is_default: false,
            },
            DeviceLine { host: "ASIO".into(), direction: Direction::Input, name: "X".into(), format: None, is_default: false },
        ]
    }

    #[test]
    fn device_line_format() {
        let l = device_line(&umc()[0]);
        assert_eq!(
            l,
            "device host=WASAPI output name=\"OUT 1-2 (BEHRINGER UMC 404HD 192k)\" default_format=48000 Hz, 2 ch, F32 default_device=yes"
        );
        assert!(device_line(&umc()[2]).ends_with("default_format=unknown default_device=no"));
    }

    #[test]
    fn inventory_lists_hosts_devices_default_output_and_sources() {
        let hosts = vec![("WASAPI".to_string(), true), ("ASIO".to_string(), false)];
        let lines = inventory_lines(&hosts, &umc(), &["system output".into(), "output: OUT 1-2".into()]);
        assert_eq!(lines[0], "audio hosts available: WASAPI (default), ASIO");
        assert_eq!(lines.len(), 1 + 3 + 2);
        assert_eq!(
            lines[4],
            "system default output: \"OUT 1-2 (BEHRINGER UMC 404HD 192k)\" (WASAPI) format=48000 Hz, 2 ch, F32"
        );
        assert_eq!(lines[5], "selectable sources: \"system output\", \"output: OUT 1-2\"");
        let none = inventory_lines(&[], &[], &[]);
        assert_eq!(none[0], "audio hosts available: none");
        assert_eq!(none[1], "system default output: none");
    }

    #[test]
    fn prolonged_digital_silence_on_a_loopback_warns_once_about_asio() {
        let t0 = Instant::now();
        let mut w = LevelWatch::new(true, t0);
        let mut warnings = 0;
        for s in 1..=30u64 {
            let now = t0 + Duration::from_secs(s);
            w.push(&[0.0; 480], now);
            warnings += w.tick(now, 0).iter().filter(|(l, t)| *l == log::Level::Warn && t.contains("ASIO")).count();
        }
        assert_eq!(warnings, 1);
    }

    #[test]
    fn no_warning_before_ten_seconds_with_sound_or_for_an_input() {
        let t0 = Instant::now();
        let mut early = LevelWatch::new(true, t0);
        early.push(&[0.0; 10], t0);
        let lines = early.tick(t0 + REPORT_EVERY, 0);
        assert!(lines.iter().all(|(l, _)| *l != log::Level::Warn), "10 s exactly is not 'more than 10 s'");
        let mut sound = LevelWatch::new(true, t0);
        for s in 1..=25u64 {
            let now = t0 + Duration::from_secs(s);
            sound.push(&[0.2; 10], now);
            assert!(sound.tick(now, 0).iter().all(|(l, _)| *l != log::Level::Warn));
        }
        let mut input = LevelWatch::new(false, t0);
        input.push(&[0.0; 10], t0);
        assert!(input.tick(t0 + Duration::from_secs(30), 0).iter().all(|(l, _)| *l != log::Level::Warn));
    }

    #[test]
    fn a_stream_without_any_block_counts_as_silent() {
        // WASAPI loopback delivers nothing while nothing plays.
        let t0 = Instant::now();
        let mut w = LevelWatch::new(true, t0);
        let lines = w.tick(t0 + Duration::from_secs(11), 3);
        assert!(lines[0].1.contains("blocks=0") && lines[0].1.contains("xruns=3"));
        assert!(lines.iter().any(|(l, _)| *l == log::Level::Warn));
    }

    #[test]
    fn level_report_is_periodic() {
        let t0 = Instant::now();
        let mut w = LevelWatch::new(false, t0);
        w.push(&[0.5, -0.5], t0);
        assert!(w.tick(t0 + Duration::from_secs(9), 0).is_empty());
        let lines = w.tick(t0 + Duration::from_secs(10), 0);
        assert!(lines[0].1.contains("peak=0.5000") && lines[0].1.contains("rms=0.5000"));
        assert!(w.tick(t0 + Duration::from_secs(11), 0).is_empty());
    }

    #[test]
    fn xrun_lines_are_rate_limited() {
        let t0 = Instant::now();
        let mut x = XrunLog::new();
        assert!(x.line(t0, 1).is_some());
        assert!(x.line(t0 + Duration::from_secs(1), 2).is_none());
        assert!(x.line(t0 + Duration::from_secs(2), 3).is_none());
        let l = x.line(t0 + XRUN_LOG_EVERY, 4).expect("written again after the delay");
        assert!(l.contains("total=4") && l.contains("since_last_line=3"));
    }
}
