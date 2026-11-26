//! Cote Master : demarrage du thread reseau (envoi, audio, reception de status) et API interne
//! non audio que l'interface appelle (plein ecran, export, lancement de Projekt).

use crate::emitter::Emitter;
use crate::launch::{launch_projekt, LaunchOutcome};
use crate::queue::channel;
use crate::sender::{self, Kind, MasterParts, SenderHandle};
use crate::status::{StatusShared, StatusSnapshot};
use crate::{AudioBlock, Control, Event, AUDIO_QUEUE_BLOCKS, QUEUE_CAPACITY};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;

pub const DEFAULT_EXPORT: (i32, i32, i32) = (3840, 2160, 60);

struct Inner {
    handle: SenderHandle,
    status: Arc<StatusShared>,
    lost: Arc<AtomicU64>,
}

/// Poignee clonable pour l'interface. Le thread reseau s'arrete quand la derniere copie
/// (et l'emetteur) est detruite. Aucune de ces methodes n'est a appeler depuis `process()`.
#[derive(Clone)]
pub struct MasterApi {
    inner: Arc<Inner>,
}

impl MasterApi {
    /// Etat de Projekt (connecte si un status est arrive il y a moins de 5 s).
    pub fn status(&self) -> StatusSnapshot {
        self.inner.status.snapshot()
    }

    /// Nombre de blocs audio perdus parce que la file etait pleine.
    pub fn lost_blocks(&self) -> u64 {
        self.inner.lost.load(Ordering::Relaxed)
    }

    pub fn send(&self, c: Control) -> std::io::Result<()> {
        self.inner.handle.send_control(&c)
    }

    pub fn fullscreen(&self, on: bool) -> std::io::Result<()> {
        self.send(Control::Fullscreen(on))
    }

    pub fn export(&self, width: i32, height: i32, fps: i32) -> std::io::Result<()> {
        self.send(Control::Export { width, height, fps })
    }

    /// Export avec les valeurs par defaut du contrat (3840 x 2160, 60 i/s).
    pub fn export_default(&self) -> std::io::Result<()> {
        let (w, h, f) = DEFAULT_EXPORT;
        self.export(w, h, f)
    }

    pub fn export_cancel(&self) -> std::io::Result<()> {
        self.send(Control::ExportCancel)
    }

    /// Lance Projekt (chemin vide = chemin par defaut), sauf s'il repond deja.
    pub fn launch_projekt(&self, path: &str) -> Result<LaunchOutcome, String> {
        launch_projekt(path, &self.inner.status)
    }
}

/// Demarre le Master vers 127.0.0.1:port (variable `PROJEKT_LINK_PORT`).
pub fn start_master(initial_slot: u8) -> std::io::Result<(Emitter, MasterApi)> {
    let addr = SocketAddr::from(([127, 0, 0, 1], crate::port_from_env()));
    start_master_to(addr, initial_slot)
}

pub fn start_master_to(addr: SocketAddr, initial_slot: u8) -> std::io::Result<(Emitter, MasterApi)> {
    let (producer, consumer) = channel::<Event>(QUEUE_CAPACITY);
    let (audio_p, audio_c) = channel::<AudioBlock>(AUDIO_QUEUE_BLOCKS);
    let slot = Arc::new(AtomicU8::new(initial_slot));
    let status = Arc::new(StatusShared::new());
    let lost = Arc::new(AtomicU64::new(0));
    let parts = MasterParts { audio: audio_c, status: status.clone() };
    let handle = sender::spawn(addr, Kind::Master, slot.clone(), consumer, Some(parts))?;
    let emitter = Emitter::new(producer, slot, false).with_master(audio_p, lost.clone()).with_remote_capture(status.capture_flag());
    Ok((emitter, MasterApi { inner: Arc::new(Inner { handle, status, lost }) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emitter::{Frame, MasterState, TransportSnapshot};
    use crate::osc;
    use std::net::UdpSocket;
    use std::time::{Duration, Instant};

    fn recv(sock: &UdpSocket) -> (Vec<u8>, SocketAddr) {
        let mut b = [0u8; 8192];
        let (n, from) = sock.recv_from(&mut b).expect("datagramme attendu");
        (b[..n].to_vec(), from)
    }

    fn frame(master: MasterState) -> Frame {
        Frame {
            samples: 512,
            sample_rate: 48000.0,
            slot: 16,
            macros: [0.0; 8],
            transport: TransportSnapshot { playing: true, ..Default::default() },
            master,
        }
    }

    #[test]
    fn bouclage_control_audio_et_status() {
        let projekt = UdpSocket::bind("127.0.0.1:0").unwrap();
        projekt.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let (mut em, api) = start_master_to(projekt.local_addr().unwrap(), 16).unwrap();

        // hello kind master, slot 16
        let (hello, from) = recv(&projekt);
        let mut e = Vec::new();
        osc::encode_hello(&mut e, 16, "master", crate::VERSION);
        assert_eq!(hello, e);

        // control : commandes automatisees. Le premier bloc n'envoie pas `capture` (etat initial non
        // synchronise) : il est envoye au changement, au bloc suivant.
        em.process(&frame(MasterState { scene: 5, black: 0.25, capture: false }));
        em.process(&frame(MasterState { scene: 5, black: 0.25, capture: true }));
        let mut got_control = Vec::new();
        let mut got_other = 0;
        let deadline = Instant::now() + Duration::from_secs(3);
        while got_control.len() < 3 && Instant::now() < deadline {
            let (d, _) = recv(&projekt);
            if d.starts_with(b"/projekt/control") {
                got_control.push(d);
            } else {
                got_other += 1;
            }
        }
        assert!(got_other > 0, "macros et transport attendus");
        let mut exp = Vec::new();
        let mut want = Vec::new();
        for c in [Control::Scene(5), Control::Black(0.25), Control::Capture(true)] {
            osc::encode_control(&mut exp, &c);
            want.push(exp.clone());
        }
        assert_eq!(got_control, want);

        // control : API interne de l'interface (partie non audio)
        api.fullscreen(true).unwrap();
        api.export(1920, 1080, 30).unwrap();
        api.export_cancel().unwrap();
        for c in [
            Control::Fullscreen(true),
            Control::Export { width: 1920, height: 1080, fps: 30 },
            Control::ExportCancel,
        ] {
            osc::encode_control(&mut exp, &c);
            loop {
                let (d, _) = recv(&projekt);
                if d.starts_with(b"/projekt/control") {
                    assert_eq!(d, exp);
                    break;
                }
            }
        }

        // audio : un bloc de 512 trames pendant la capture
        let l = vec![0.25f32; 512];
        let r = vec![-0.25f32; 512];
        em.capture_audio(&l, &r, 96000, 4.0, 120.0, 48000.0, true, true);
        loop {
            let (d, _) = recv(&projekt);
            if d.starts_with(b"/projekt/audio") {
                let mut blk = AudioBlock::empty();
                blk.sample_pos = 96000;
                blk.beats = 4.0;
                blk.sample_rate = 48000;
                blk.frames = 512;
                for k in 0..512 {
                    blk.pcm[2 * k] = 8192;
                    blk.pcm[2 * k + 1] = -8192;
                }
                osc::encode_audio(&mut exp, &blk);
                assert_eq!(d, exp);
                assert_eq!(d.len(), 16 + 8 + 8 + 8 + 4 + 4 + 4 + 2048);
                break;
            }
        }

        // status : Projekt repond a la source du hello, l'etat partage est mis a jour
        assert!(!api.status().connected);
        let st = osc::Status {
            connected: true,
            scene: "Pendules".into(),
            capture: 2,
            export_progress: 0.5,
            message: "Export 50 %".into(),
        };
        osc::encode_status(&mut exp, &st);
        projekt.send_to(&exp, from).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !api.status().connected && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        let snap = api.status();
        assert!(snap.connected);
        assert_eq!(snap.scene, "Pendules");
        assert_eq!(snap.capture, 2);
        assert_eq!(snap.export_progress, 0.5);
        assert_eq!(snap.message, "Export 50 %");
        assert_eq!(api.lost_blocks(), 0);
    }

    #[test]
    fn lancement_ignore_si_projekt_repond() {
        let projekt = UdpSocket::bind("127.0.0.1:0").unwrap();
        projekt.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let (_em, api) = start_master_to(projekt.local_addr().unwrap(), 16).unwrap();
        let (_, from) = recv(&projekt);
        let mut b = Vec::new();
        osc::encode_status(
            &mut b,
            &osc::Status { connected: true, scene: String::new(), capture: 0, export_progress: -1.0, message: String::new() },
        );
        projekt.send_to(&b, from).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while !api.status().connected && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(api.launch_projekt("/chemin/inexistant"), Ok(LaunchOutcome::AlreadyRunning));
    }
}
