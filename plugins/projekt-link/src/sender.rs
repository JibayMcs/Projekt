//! Thread d'envoi : vide la file, encode en OSC, envoie en UDP. Emet aussi `/projekt/hello`
//! au demarrage puis toutes les 2 s.

use crate::osc::{encode_event, encode_hello};
use crate::queue::Consumer;
use crate::Event;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const HELLO_PERIOD: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Notes,
    Fx,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Notes => "notes",
            Kind::Fx => "fx",
        }
    }
}

/// Arrete et attend le thread d'envoi a la destruction.
pub struct SenderHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for SenderHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub fn spawn(
    dest: SocketAddr,
    kind: Kind,
    slot: Arc<AtomicU8>,
    mut consumer: Consumer<Event>,
) -> std::io::Result<SenderHandle> {
    let socket = UdpSocket::bind(("127.0.0.1", 0))?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let thread = std::thread::Builder::new()
        .name("projekt-link-sender".into())
        .spawn(move || {
            let mut buf: Vec<u8> = Vec::with_capacity(128);
            let mut next_hello = Instant::now();
            while !stop2.load(Ordering::Acquire) {
                let now = Instant::now();
                if now >= next_hello {
                    encode_hello(&mut buf, slot.load(Ordering::Relaxed), kind.as_str(), crate::VERSION);
                    let _ = socket.send_to(&buf, dest);
                    next_hello = now + HELLO_PERIOD;
                }
                let mut any = false;
                while let Some(ev) = consumer.pop() {
                    any = true;
                    encode_event(&mut buf, &ev);
                    let _ = socket.send_to(&buf, dest);
                }
                if !any {
                    std::thread::sleep(POLL);
                }
            }
        })?;
    Ok(SenderHandle { stop, thread: Some(thread) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{channel, osc};

    fn recv(sock: &UdpSocket) -> Vec<u8> {
        let mut b = [0u8; 256];
        let (n, _) = sock.recv_from(&mut b).expect("datagramme attendu");
        b[..n].to_vec()
    }

    #[test]
    fn bouclage_udp() {
        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        rx.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let dest = rx.local_addr().unwrap();

        let (mut p, c) = channel::<Event>(64);
        let slot = Arc::new(AtomicU8::new(7));
        let handle = spawn(dest, Kind::Notes, slot, c).unwrap();

        // 1) hello au demarrage
        let mut expected = Vec::new();
        osc::encode_hello(&mut expected, 7, "notes", crate::VERSION);
        assert_eq!(recv(&rx), expected);

        // 2) les evenements arrivent dans l'ordre, octet par octet
        let evs = [
            Event::Note { slot: 7, note: 64, velocity: 0.5, channel: 2 },
            Event::Macro { slot: 7, index: 3, value: 0.75 },
            Event::Level { slot: 7, rms: 0.1, peak: 0.9 },
            Event::Transport { playing: true, bpm: 128.0, beats: 16.5, num: 4, den: 4 },
        ];
        for e in evs {
            assert!(p.push(e));
        }
        for e in evs {
            let mut exp = Vec::new();
            osc::encode_event(&mut exp, &e);
            assert_eq!(recv(&rx), exp);
        }
        drop(handle);
    }
}
