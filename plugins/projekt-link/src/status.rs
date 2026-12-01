//! Projekt state read by the interface, written by the network thread on reception of `/projekt/status`.
//! A lock here is harmless: neither the audio thread nor `process()` touches it.

use crate::osc::Status;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Without a `status` for this delay, Projekt is considered disconnected.
pub const CONNECTED_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq)]
pub struct StatusSnapshot {
    pub connected: bool,
    pub scene: String,
    /// 0 disarmed, 1 armed, 2 recording
    pub capture: i32,
    /// -1 no export, 0 to 1 in progress
    pub export_progress: f32,
    pub message: String,
}

impl Default for StatusSnapshot {
    fn default() -> Self {
        Self { connected: false, scene: String::new(), capture: 0, export_progress: -1.0, message: String::new() }
    }
}

struct Inner {
    last: Option<Instant>,
    snap: StatusSnapshot,
}

pub struct StatusShared {
    inner: Mutex<Inner>,
    /// Last `capture` received, readable without a lock by the audio thread.
    capture: Arc<AtomicI32>,
}

impl Default for StatusShared {
    fn default() -> Self {
        Self::new()
    }
}

impl StatusShared {
    pub fn new() -> Self {
        Self { inner: Mutex::new(Inner { last: None, snap: StatusSnapshot::default() }), capture: Arc::new(AtomicI32::new(0)) }
    }

    /// Atomic of the last `capture` received (0 disarmed, 1 armed, 2 recording).
    pub fn capture_flag(&self) -> Arc<AtomicI32> {
        self.capture.clone()
    }

    pub fn update(&self, st: Status) {
        self.update_at(st, Instant::now());
    }

    pub fn update_at(&self, st: Status, now: Instant) {
        self.capture.store(st.capture, Ordering::Relaxed);
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.last = Some(now);
        g.snap = StatusSnapshot {
            connected: st.connected,
            scene: st.scene,
            capture: st.capture,
            export_progress: st.export_progress,
            message: st.message,
        };
    }

    pub fn snapshot(&self) -> StatusSnapshot {
        self.snapshot_at(Instant::now())
    }

    /// Snapshot; `connected` is false if the last status is 5 s old or more (or does not exist).
    pub fn snapshot_at(&self, now: Instant) -> StatusSnapshot {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = g.snap.clone();
        s.connected = s.connected && g.last.map_or(false, |t| now.saturating_duration_since(t) < CONNECTED_TIMEOUT);
        s
    }

    pub fn is_connected(&self) -> bool {
        self.snapshot().connected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st() -> Status {
        Status { connected: true, scene: "S".into(), capture: 1, export_progress: 0.5, message: "m".into() }
    }

    #[test]
    fn disconnected_at_start() {
        assert!(!StatusShared::new().snapshot().connected);
    }

    #[test]
    fn connected_under_5_s() {
        let sh = StatusShared::new();
        let t0 = Instant::now();
        sh.update_at(st(), t0);
        let s = sh.snapshot_at(t0 + Duration::from_millis(4900));
        assert!(s.connected);
        assert_eq!((s.scene.as_str(), s.capture, s.export_progress, s.message.as_str()), ("S", 1, 0.5, "m"));
        assert!(!sh.snapshot_at(t0 + Duration::from_secs(5)).connected);
    }
}
