//! Etat de Projekt lu par l'interface, ecrit par le thread reseau a la reception de `/projekt/status`.
//! Un verrou ici est sans danger : ni le thread audio ni `process()` n'y touchent.

use crate::osc::Status;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Sans `status` depuis ce delai, Projekt est considere deconnecte.
pub const CONNECTED_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq)]
pub struct StatusSnapshot {
    pub connected: bool,
    pub scene: String,
    /// 0 desarmee, 1 armee, 2 enregistre
    pub capture: i32,
    /// -1 aucun export, 0 a 1 en cours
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
    /// Dernier `capture` recu, lisible sans verrou par le thread audio.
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

    /// Atomique du dernier `capture` recu (0 desarmee, 1 armee, 2 enregistre).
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

    /// Instantane ; `connected` vaut faux si le dernier status date de 5 s ou plus (ou n'existe pas).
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
    fn deconnecte_au_depart() {
        assert!(!StatusShared::new().snapshot().connected);
    }

    #[test]
    fn connecte_moins_de_5_s() {
        let sh = StatusShared::new();
        let t0 = Instant::now();
        sh.update_at(st(), t0);
        let s = sh.snapshot_at(t0 + Duration::from_millis(4900));
        assert!(s.connected);
        assert_eq!((s.scene.as_str(), s.capture, s.export_progress, s.message.as_str()), ("S", 1, 0.5, "m"));
        assert!(!sh.snapshot_at(t0 + Duration::from_secs(5)).connected);
    }
}
