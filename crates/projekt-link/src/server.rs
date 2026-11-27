//! Thread de réception UDP et poignée côté application.

use crate::state::{LinkSnapshot, LinkState};
use projekt_link_core::osc::{Incoming, Status, decode_incoming, encode_status};
use projekt_link_core::{Control, Event};
use std::collections::VecDeque;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Nombre maximal de commandes en attente (les plus anciennes sont perdues au-delà).
const MAX_CONTROLS: usize = 256;

/// Ce que l'application fournit à Projekt Link Master dans `/projekt/status`.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusInfo {
    pub scene: String,
    /// 0 désarmée, 1 armée, 2 enregistre (toujours 0 pour l'instant)
    pub capture: i32,
    /// -1 aucun export, 0 à 1 en cours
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
    /// adresse source du dernier `hello` de kind master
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

/// Poignée de la réception : arrête le thread à la destruction.
pub struct LinkHandle {
    shared: Arc<Mutex<Shared>>,
    socket: UdpSocket,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl LinkHandle {
    /// Écoute sur 127.0.0.1, port `PROJEKT_LINK_PORT` ou 47810.
    pub fn start() -> std::io::Result<Self> {
        Self::start_on(SocketAddr::from(([127, 0, 0, 1], projekt_link_core::port_from_env())))
    }

    /// Écoute sur l'adresse donnée (port 0 : choisi par le système, voir `local_addr`).
    pub fn start_on(addr: SocketAddr) -> std::io::Result<Self> {
        let socket = UdpSocket::bind(addr)?;
        socket.set_read_timeout(Some(Duration::from_millis(100)))?;
        let rx = socket.try_clone()?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (shared, stop) = (shared.clone(), stop.clone());
            std::thread::Builder::new().name("projekt-link".into()).spawn(move || receive(rx, shared, stop))?
        };
        Ok(Self { shared, socket, stop, thread: Some(thread) })
    }

    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Copie de l'état à l'instant présent (verrou tenu le temps de la copie).
    pub fn snapshot(&self) -> LinkSnapshot {
        self.snapshot_at(Instant::now())
    }

    pub fn snapshot_at(&self, at: Instant) -> LinkSnapshot {
        LinkSnapshot { state: lock(&self.shared).state.clone(), at }
    }

    /// Vide la file des commandes du Master (scene, black, fullscreen, capture, export, export_cancel).
    pub fn drain_controls(&self) -> Vec<Control> {
        lock(&self.shared).controls.drain(..).collect()
    }

    /// Fournit l'état à annoncer au Master ; renvoyé tout de suite s'il a changé.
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

    /// Raccourci : scène, avancement d'export (-1 aucun) et message ; capture reste à 0.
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

fn receive(sock: UdpSocket, shared: Arc<Mutex<Shared>>, stop: Arc<AtomicBool>) {
    let mut buf = [0u8; 4096];
    while !stop.load(Ordering::Acquire) {
        let Ok((n, src)) = sock.recv_from(&mut buf) else { continue };
        let Some(msg) = decode_incoming(&buf[..n]) else { continue };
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
    fn reception_de_tous_les_messages() {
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
        // octets invalides ignorés
        tx.send_to(b"n'importe quoi", dest).unwrap();
        assert!(wait_for(|| h.snapshot().transport().playing));
        let s = h.snapshot();
        assert!(s.present(5));
        assert_eq!(s.slot(5).unwrap().kind, "notes");
        assert_eq!(s.slot(5).unwrap().held()[0].note, 64);
        assert_eq!(s.slot(5).unwrap().held()[0].channel, 2);
        assert_eq!(s.macro_value(5, 2), 0.4);
        assert_eq!((s.level_rms(5), s.level_peak(5)), (0.1, 0.3));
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
    fn reponse_status_au_master() {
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
        // changement d'état : renvoyé sans nouveau hello
        h.set_status_parts("Drop", 0.5, "export");
        let n = master.recv(&mut rx).unwrap();
        let st = decode_status(&rx[..n]).unwrap();
        assert_eq!((st.scene.as_str(), st.export_progress), ("Drop", 0.5));
    }

    #[test]
    fn pas_de_reponse_hors_master() {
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
