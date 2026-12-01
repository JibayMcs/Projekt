//! Sending thread: drains the queue, encodes as OSC, sends over UDP. Also emits `/projekt/hello`
//! at startup then every 2 s.

use crate::osc::{decode_status, encode_audio, encode_control, encode_event, encode_hello};
use crate::queue::Consumer;
use crate::status::StatusShared;
use crate::{AudioBlock, Control, Event};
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
    Master,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Notes => "notes",
            Kind::Fx => "fx",
            Kind::Master => "master",
        }
    }
}

/// Stops and joins the sending thread on drop.
pub struct SenderHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    socket: Arc<UdpSocket>,
    dest: SocketAddr,
}

impl SenderHandle {
    /// Sends a command from the calling thread (interface, never the audio thread).
    pub fn send_control(&self, c: &Control) -> std::io::Result<()> {
        let mut buf = Vec::with_capacity(96);
        encode_control(&mut buf, c);
        self.socket.send_to(&buf, self.dest).map(|_| ())
    }
}

/// Master-specific parts: audio queue and shared state written by the reception of `/projekt/status`.
pub struct MasterParts {
    pub audio: Consumer<AudioBlock>,
    pub status: Arc<StatusShared>,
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
    master: Option<MasterParts>,
) -> std::io::Result<SenderHandle> {
    let socket = Arc::new(UdpSocket::bind(("127.0.0.1", 0))?);
    // Non-blocking read: the same socket sends and receives (Projekt replies to the hello source).
    socket.set_nonblocking(true)?;
    let socket2 = socket.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let stop2 = stop.clone();
    let mut master = master;
    let thread = std::thread::Builder::new()
        .name("projekt-link-sender".into())
        .spawn(move || {
            let mut buf: Vec<u8> = Vec::with_capacity(4352);
            let mut rx = [0u8; 2048];
            let socket = socket2;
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
                if let Some(m) = master.as_mut() {
                    while let Some(block) = m.audio.pop() {
                        any = true;
                        encode_audio(&mut buf, &block);
                        let _ = socket.send_to(&buf, dest);
                    }
                    loop {
                        match socket.recv_from(&mut rx) {
                            Ok((n, _)) => {
                                any = true;
                                if let Some(st) = decode_status(&rx[..n]) {
                                    m.status.update(st);
                                }
                            }
                            // Windows reports through this error that a previous send went unanswered.
                            Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => continue,
                            Err(_) => break,
                        }
                    }
                }
                if !any {
                    std::thread::sleep(POLL);
                }
            }
        })?;
    Ok(SenderHandle { stop, thread: Some(thread), socket, dest })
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
    fn udp_loopback() {
        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        rx.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let dest = rx.local_addr().unwrap();

        let (mut p, c) = channel::<Event>(64);
        let slot = Arc::new(AtomicU8::new(7));
        let handle = spawn(dest, Kind::Notes, slot, c, None).unwrap();

        // 1) hello at startup
        let mut expected = Vec::new();
        osc::encode_hello(&mut expected, 7, "notes", crate::VERSION);
        assert_eq!(recv(&rx), expected);

        // 2) events arrive in order, byte by byte
        let evs = [
            Event::Note { slot: 7, note: 64, velocity: 0.5, channel: 2 },
            Event::Macro { slot: 7, index: 3, value: 0.75 },
            Event::Level { slot: 7, rms: 0.1, peak: 0.9 },
            Event::Analysis { slot: 7, values: [0.9, 0.5, 0.1, 0.3, 1.0, 0.0, 0.2] },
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
