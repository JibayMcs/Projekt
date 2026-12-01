//! Render rate limit: engine and outputs (a frame is evaluated and presented at most
//! at the chosen rate). Setting stored in the configuration folder (`frame_rate.txt`).
//!
//! - `Unlimited`: no waiting, presentation without vertical sync (`AutoNoVsync`).
//!   Used to measure the real cost of a frame.
//! - `30`, `60`, `120`: the graph is re-evaluated only once every 1/N s (the interface can
//!   redraw more often, on an input event: the output then keeps its last
//!   frame), presentation synchronized to the screen.
//! - `Synchro`: one frame per screen refresh (`AutoVsync`), default behavior.

use std::time::{Duration, Instant};

use eframe::egui_wgpu::SurfaceConfig;
use eframe::wgpu::PresentMode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameLimit {
    Unlimited,
    I30,
    I60,
    I120,
    Sync,
}

impl FrameLimit {
    pub const ALL: [FrameLimit; 5] = [FrameLimit::Unlimited, FrameLimit::I30, FrameLimit::I60, FrameLimit::I120, FrameLimit::Sync];

    /// Interface text.
    pub fn label(self) -> &'static str {
        match self {
            FrameLimit::Unlimited => crate::theme::label_of("frame_rate.unlimited"),
            FrameLimit::I30 => "30 i/s",
            FrameLimit::I60 => "60 i/s",
            FrameLimit::I120 => "120 i/s",
            FrameLimit::Sync => crate::theme::label_of("frame_rate.sync"),
        }
    }

    /// Configuration file key.
    pub fn key(self) -> &'static str {
        match self {
            FrameLimit::Unlimited => "unlimited",
            FrameLimit::I30 => "30",
            FrameLimit::I60 => "60",
            FrameLimit::I120 => "120",
            FrameLimit::Sync => "sync",
        }
    }

    /// Reads a stored key; `None` if it is unknown (altered file, other version).
    pub fn from_key(key: &str) -> Option<FrameLimit> {
        FrameLimit::ALL.into_iter().find(|l| l.key() == key.trim())
    }

    /// Minimum period between two frames, `None` if the rate is not limited by Projekt.
    pub fn period(self) -> Option<Duration> {
        match self {
            FrameLimit::I30 => Some(Duration::from_secs_f64(1.0 / 30.0)),
            FrameLimit::I60 => Some(Duration::from_secs_f64(1.0 / 60.0)),
            FrameLimit::I120 => Some(Duration::from_secs_f64(1.0 / 120.0)),
            FrameLimit::Unlimited | FrameLimit::Sync => None,
        }
    }

    /// Real rate bound: the graph is re-evaluated if the period has elapsed since the
    /// last evaluation (always without limit: `Unlimited`, `Synchro`).
    pub fn must_evaluate(self, now: Instant, last_evaluation: Instant) -> bool {
        self.period().is_none_or(|p| now.saturating_duration_since(last_evaluation) >= p)
    }

    /// Presentation mode of the main surface.
    pub fn presentation(self) -> PresentMode {
        match self {
            FrameLimit::Unlimited => PresentMode::AutoNoVsync,
            _ => PresentMode::AutoVsync,
        }
    }

    /// Surface configuration to apply (at launch, then on each change).
    pub fn surface(self) -> SurfaceConfig {
        SurfaceConfig { present_mode: self.presentation(), desired_maximum_frame_latency: Some(1) }
    }
}

impl Default for FrameLimit {
    fn default() -> Self {
        FrameLimit::Sync
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_can_be_read_back() {
        for l in FrameLimit::ALL {
            assert_eq!(FrameLimit::from_key(l.key()), Some(l));
        }
        assert_eq!(FrameLimit::from_key(" 60\n"), Some(FrameLimit::I60));
        assert_eq!(FrameLimit::from_key("42"), None);
    }

    #[test]
    fn the_period_follows_the_rate() {
        assert_eq!(FrameLimit::Unlimited.period(), None);
        assert_eq!(FrameLimit::Sync.period(), None);
        let p = FrameLimit::I60.period().unwrap().as_secs_f64();
        assert!((p - 1.0 / 60.0).abs() < 1e-9);
        assert!(FrameLimit::I30.period().unwrap() > FrameLimit::I120.period().unwrap());
    }

    #[test]
    fn the_bound_evaluates_only_once_per_period() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        // 30 fps: period of 33.3 ms.
        assert!(!FrameLimit::I30.must_evaluate(t0, t0), "right after an evaluation");
        assert!(!FrameLimit::I30.must_evaluate(ms(33), t0), "before the end of the period");
        assert!(FrameLimit::I30.must_evaluate(ms(34), t0), "period elapsed");
        assert!(FrameLimit::I120.must_evaluate(ms(9), t0));
        assert!(!FrameLimit::I60.must_evaluate(ms(16), t0));
        // Clock going backwards (last evaluation in the future): no evaluation, no panic.
        assert!(!FrameLimit::I60.must_evaluate(t0, ms(100)));
        // Without limit: always.
        for l in [FrameLimit::Unlimited, FrameLimit::Sync] {
            assert!(l.must_evaluate(t0, t0));
            assert!(l.must_evaluate(t0, ms(100)));
        }
    }

    #[test]
    fn unlimited_does_not_sync_to_the_screen() {
        assert_eq!(FrameLimit::Unlimited.presentation(), PresentMode::AutoNoVsync);
        assert_eq!(FrameLimit::I30.presentation(), PresentMode::AutoVsync);
        assert_eq!(FrameLimit::default(), FrameLimit::Sync);
    }
}
