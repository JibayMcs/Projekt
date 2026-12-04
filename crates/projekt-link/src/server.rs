//! UDP receiving thread and application-side handle.

use crate::control::ControlSender;
use crate::state::{LinkSnapshot, LinkState};
use projekt_link_core::osc::{Incoming, Status, decode_incoming, encode_control_message, encode_status};
use projekt_link_core::{Control, ControlMessage, Event};
use std::collections::VecDeque;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Maximum number of pending commands (the oldest are dropped beyond it).
const MAX_CONTROLS: usize = 256;

/// What the application provides to Projekt Link Master in `/projekt/status`.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusInfo {
    pub scene: String,
    /// 0 disarmed, 1 armed, 2 recording (always 0 for now)
    pub capture: i32,
    /// -1 no export, 0 to 1 in progress
    pub export_progress: f32,
    pub message: String,
}

impl Default for StatusInfo {
    fn default() -> Self {
        Self { scene: String::new(), capture: 0, export_progress: -1.0, message: String::new() }
    }
}

#[derive(Default)]
struct Shared {
    state: LinkState,
    controls: VecDeque<Control>,
    status: StatusInfo,
    /// source address of the last `hello` of kind master
    master: Option<SocketAddr>,
}

fn lock(m: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn status_bytes(info: &StatusInfo) -> Vec<u8> {
    let mut buf = Vec::with_capacity(96);
    encode_status(
        &mut buf,
        &Status {
            connected: true,
            scene: info.scene.clone(),
            capture: info.capture,
            export_progress: info.export_progress,
            message: info.message.clone(),
        },
    );
    buf
}

/// Receiving handle: stops the thread when dropped.
pub struct LinkHandle {
    shared: Arc<Mutex<Shared>>,
    control: ControlSender,
    socket: UdpSocket,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl LinkHandle {
    /// Listens on 127.0.0.1, port `PROJEKT_LINK_PORT` or 47810.
    pub fn start() -> std::io::Result<Self> {
        Self::start_on(SocketAddr::from(([127, 0, 0, 1], projekt_link_core::port_from_env())))
    }

    /// Listens on the given address (port 0: chosen by the system, see `local_addr`).
    pub fn start_on(addr: SocketAddr) -> std::io::Result<Self> {
        let socket = UdpSocket::bind(addr)?;
        socket.set_read_timeout(Some(Duration::from_millis(100)))?;
        let rx = socket.try_clone()?;
        let control = ControlSender::new();
        let mut initial = Shared::default();
        initial.state.control = Some(control.clone());
        let shared = Arc::new(Mutex::new(initial));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (shared, stop, control) = (shared.clone(), stop.clone(), control.clone());
            std::thread::Builder::new().name("projekt-link".into()).spawn(move || receive(rx, shared, control, stop))?
        };
        Ok(Self { shared, control, socket, stop, thread: Some(thread) })
    }

    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Sender to the Projekt Link Control plugins (also in every snapshot, see
    /// `LinkSnapshot::control`). Non-blocking, usable from any thread.
    pub fn control(&self) -> ControlSender {
        self.control.clone()
    }

    /// Copy of the current state (lock held only for the duration of the copy).
    pub fn snapshot(&self) -> LinkSnapshot {
        self.snapshot_at(Instant::now())
    }

    pub fn snapshot_at(&self, at: Instant) -> LinkSnapshot {
        LinkSnapshot { state: lock(&self.shared).state.clone(), at }
    }

    /// Drains the Master command queue (scene, black, fullscreen, capture, export, export_cancel).
    pub fn drain_controls(&self) -> Vec<Control> {
        lock(&self.shared).controls.drain(..).collect()
    }

    /// Provides the state to announce to the Master; sent right away if it changed.
    pub fn set_status(&self, info: StatusInfo) {
        let target = {
            let mut sh = lock(&self.shared);
            if sh.status == info {
                return;
            }
            sh.status = info.clone();
            sh.master
        };
        if let Some(dest) = target {
            let _ = self.socket.send_to(&status_bytes(&info), dest);
        }
    }

    /// Shortcut: scene, export progress (-1 none) and message; capture stays at 0.
    pub fn set_status_parts(&self, scene: &str, export_progress: f32, message: &str) {
        let mut info = lock(&self.shared).status.clone();
        info.scene = scene.into();
        info.export_progress = export_progress;
        info.message = message.into();
        self.set_status(info);
    }
}

impl Drop for LinkHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn receive(sock: UdpSocket, shared: Arc<Mutex<Shared>>, control: ControlSender, stop: Arc<AtomicBool>) {
    let mut buf = [0u8; 4096];
    let mut ack = Vec::with_capacity(32);
    while !stop.load(Ordering::Acquire) {
        let Ok((n, src)) = sock.recv_from(&mut buf) else { continue };
        let Some(msg) = decode_incoming(&buf[..n]) else { continue };
        if let Incoming::ControlHello { slot, version } = &msg {
            // Acknowledged at once: the plugin stays connected even when nothing changes.
            control.register(*slot, src, version, Instant::now());
            encode_control_message(&mut ack, *slot, &ControlMessage::Ack);
            let _ = sock.send_to(&ack, src);
            continue;
        }
        let reply = {
            let mut sh = lock(&shared);
            sh.state.apply(&msg, Instant::now());
            match &msg {
                Incoming::Event(Event::Control(c)) => {
                    if sh.controls.len() >= MAX_CONTROLS {
                        sh.controls.pop_front();
                    }
                    sh.controls.push_back(*c);
                    None
                }
                Incoming::Hello { kind, .. } if kind == "master" => {
                    sh.master = Some(src);
                    Some(status_bytes(&sh.status))
                }
                _ => None,
            }
        };
        if let Some(bytes) = reply {
            let _ = sock.send_to(&bytes, src);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_link_core::osc::{decode_status, encode_event, encode_hello};

    fn handle() -> LinkHandle {
        LinkHandle::start_on("127.0.0.1:0".parse().unwrap()).unwrap()
    }

    fn wait_for(mut f: impl FnMut() -> bool) -> bool {
        for _ in 0..200 {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn receives_all_messages() {
        let h = handle();
        let dest = h.local_addr().unwrap();
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut b = Vec::new();
        encode_hello(&mut b, 5, "notes", "0.1");
        tx.send_to(&b, dest).unwrap();
        for ev in [
            Event::Note { slot: 5, note: 64, velocity: 0.8, channel: 2 },
            Event::Macro { slot: 5, index: 2, value: 0.4 },
            Event::Level { slot: 5, rms: 0.1, peak: 0.3 },
            Event::Analysis { slot: 6, values: [0.9, 0.4, 0.2, 0.5, 1.0, 0.0, 0.0] },
            Event::Transport { playing: true, bpm: 140.0, beats: 8.0, num: 3, den: 4 },
            Event::Control(Control::Scene(3)),
            Event::Control(Control::Black(0.5)),
            Event::Control(Control::Fullscreen(true)),
            Event::Control(Control::Capture(true)),
            Event::Control(Control::Export { width: 1920, height: 1080, fps: 30 }),
            Event::Control(Control::ExportCancel),
        ] {
            encode_event(&mut b, &ev);
            tx.send_to(&b, dest).unwrap();
        }
        // invalid bytes ignored
        tx.send_to(b"n'importe quoi", dest).unwrap();
        assert!(wait_for(|| h.snapshot().transport().playing));
        let s = h.snapshot();
        assert!(s.present(5));
        assert_eq!(s.slot(5).unwrap().kind, "notes");
        assert_eq!(s.slot(5).unwrap().held()[0].note, 64);
        assert_eq!(s.slot(5).unwrap().held()[0].channel, 2);
        assert_eq!(s.macro_value(5, 2), 0.4);
        assert_eq!((s.level_rms(5), s.level_peak(5)), (0.1, 0.3));
        assert_eq!(s.analysis(6).map(|v| v[..4].to_vec()), Some(vec![0.9, 0.4, 0.2, 0.5]));
        assert_eq!(s.analysis(5), None, "slot 5 sends no analysis");
        assert_eq!((s.transport().bpm, s.transport().num, s.transport().den), (140.0, 3, 4));
        assert!(wait_for(|| h.snapshot().transport().beats == 8.0));
        let mut controls = Vec::new();
        assert!(wait_for(|| {
            controls.extend(h.drain_controls());
            controls.len() >= 6
        }));
        assert_eq!(
            controls,
            vec![
                Control::Scene(3),
                Control::Black(0.5),
                Control::Fullscreen(true),
                Control::Capture(true),
                Control::Export { width: 1920, height: 1080, fps: 30 },
                Control::ExportCancel,
            ]
        );
        assert!(h.drain_controls().is_empty());
    }

    #[test]
    fn status_reply_to_master() {
        let h = handle();
        let dest = h.local_addr().unwrap();
        h.set_status_parts("Intro", -1.0, "pret");
        let master = UdpSocket::bind("127.0.0.1:0").unwrap();
        master.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut b = Vec::new();
        encode_hello(&mut b, 16, "master", "0.2");
        master.send_to(&b, dest).unwrap();
        let mut rx = [0u8; 512];
        let n = master.recv(&mut rx).unwrap();
        let st = decode_status(&rx[..n]).unwrap();
        assert_eq!(
            st,
            Status { connected: true, scene: "Intro".into(), capture: 0, export_progress: -1.0, message: "pret".into() }
        );
        // state change: sent again without a new hello
        h.set_status_parts("Drop", 0.5, "export");
        let n = master.recv(&mut rx).unwrap();
        let st = decode_status(&rx[..n]).unwrap();
        assert_eq!((st.scene.as_str(), st.export_progress), ("Drop", 0.5));
    }

    /// Contract version 1 to 3 (an older plugin): no `/projekt/analysis`, everything else works.
    #[test]
    fn stream_without_analysis_still_accepted() {
        let h = handle();
        let dest = h.local_addr().unwrap();
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let mut b = Vec::new();
        encode_hello(&mut b, 3, "fx", "0.1.0");
        tx.send_to(&b, dest).unwrap();
        encode_event(&mut b, &Event::Level { slot: 3, rms: 0.25, peak: 0.5 });
        tx.send_to(&b, dest).unwrap();
        assert!(wait_for(|| h.snapshot().level_peak(3) == 0.5));
        let s = h.snapshot();
        assert!(s.present(3));
        assert_eq!(s.analysis(3), None);
        assert_eq!(s.seen_slots(), vec![3]);
    }

    #[test]
    fn control_plugin_hello_is_acknowledged_and_reachable() {
        use projekt_link_core::osc::{decode_control_message, encode_control_hello};
        let h = handle();
        let dest = h.local_addr().unwrap();
        let plugin = UdpSocket::bind("127.0.0.1:0").unwrap();
        plugin.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        assert!(!h.snapshot().control_connected(7));
        let mut b = Vec::new();
        encode_control_hello(&mut b, 7, "0.1.0");
        plugin.send_to(&b, dest).unwrap();
        let mut rx = [0u8; 128];
        let n = plugin.recv(&mut rx).unwrap();
        assert_eq!(decode_control_message(&rx[..n]), Some((7, ControlMessage::Ack)));
        let snap = h.snapshot();
        assert!(snap.control_connected(7));
        assert!(!snap.control_connected(8));
        // A control hello is not a presence of the sending plugins.
        assert!(!snap.present(7));
        let note = ControlMessage::Note { channel: 0, note: 60, velocity: 100 };
        assert_eq!(snap.control().unwrap().send(7, &[note]), Ok(1));
        let n = plugin.recv(&mut rx).unwrap();
        assert_eq!(decode_control_message(&rx[..n]), Some((7, note)));
        assert_eq!(h.control(), *snap.control().unwrap());
    }

    #[test]
    fn no_reply_outside_master() {
        let h = handle();
        let dest = h.local_addr().unwrap();
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        tx.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
        let mut b = Vec::new();
        encode_hello(&mut b, 1, "fx", "0.1");
        tx.send_to(&b, dest).unwrap();
        assert!(tx.recv(&mut [0u8; 64]).is_err());
    }
}
