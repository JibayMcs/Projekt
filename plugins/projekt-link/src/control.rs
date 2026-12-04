//! Projekt Link Control (contract version 5): the reverse direction, Projekt to the DAW.
//!
//! A network thread sends `/projekt/control/hello` (slot) every 2 s and receives, on the source
//! port of that socket, the control messages Projekt sends back. Each message is stamped with its
//! arrival time and pushed into a lock-free SPSC queue. In `process()`, [`ControlPlayer`] pops
//! them and turns them into MIDI events placed in the block by their arrival time (one block of
//! latency, without jitter). It keeps the held notes in a fixed bit set and releases them when
//! Projekt disappears (no message for 5 s), when the slot changes, on `panic` and after a
//! deactivation. Nothing on the audio side allocates, locks or touches the network.

use crate::osc::{decode_control_message, encode_control_hello};
use crate::queue::{channel, Consumer, Producer};
use crate::sender::HELLO_PERIOD;
use crate::ControlMessage;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Without any message from Projekt for this delay (it acknowledges every hello), Projekt is
/// considered gone and every held note is released.
pub const PROJEKT_TIMEOUT: Duration = Duration::from_secs(5);
/// Messages waiting for the audio thread (power of 2).
pub const CONTROL_QUEUE: usize = 1024;
/// Controller number of the "All Notes Off" channel mode message.
pub const ALL_NOTES_OFF: u8 = 123;
/// A gap between two blocks longer than this (host stall, first block): the messages are played
/// at the start of the block instead of being spread.
const MAX_WINDOW_NS: u64 = 200_000_000;
const RECV_TIMEOUT: Duration = Duration::from_millis(10);

/// A message with its arrival time (nanoseconds since the epoch of the player).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timed {
    pub at_ns: u64,
    pub msg: ControlMessage,
}

/// State shared between the network thread and the audio thread, atomics only.
struct Shared {
    epoch: Instant,
    /// Current slot (written by the audio thread from the parameter).
    slot: AtomicU8,
    /// Arrival of the last message of Projekt: nanoseconds since `epoch`, shifted by one (0: never).
    last_rx: AtomicU64,
}

impl Shared {
    fn now_ns(&self) -> u64 {
        self.epoch.elapsed().as_nanos() as u64
    }
}

/// Stops and joins the network thread on drop.
pub struct ControlThread {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    local: SocketAddr,
}

impl ControlThread {
    /// Address of the socket that sends the hello and receives the messages.
    pub fn local_addr(&self) -> SocketAddr {
        self.local
    }
}

impl Drop for ControlThread {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Starts the Control plugin towards 127.0.0.1:port (variable `PROJEKT_LINK_PORT`).
pub fn start_control(initial_slot: u8) -> std::io::Result<(ControlPlayer, ControlThread)> {
    start_control_to(SocketAddr::from(([127, 0, 0, 1], crate::port_from_env())), initial_slot)
}

pub fn start_control_to(dest: SocketAddr, initial_slot: u8) -> std::io::Result<(ControlPlayer, ControlThread)> {
    let socket = UdpSocket::bind(("127.0.0.1", 0))?;
    socket.set_read_timeout(Some(RECV_TIMEOUT))?;
    let local = socket.local_addr()?;
    let shared = Arc::new(Shared { epoch: Instant::now(), slot: AtomicU8::new(initial_slot), last_rx: AtomicU64::new(0) });
    let (producer, consumer) = channel::<Timed>(CONTROL_QUEUE);
    let stop = Arc::new(AtomicBool::new(false));
    let thread = {
        let (shared, stop) = (shared.clone(), stop.clone());
        std::thread::Builder::new()
            .name("projekt-link-control".into())
            .spawn(move || network(socket, dest, shared, producer, stop))?
    };
    Ok((ControlPlayer::new(consumer, shared), ControlThread { stop, thread: Some(thread), local }))
}

fn network(socket: UdpSocket, dest: SocketAddr, shared: Arc<Shared>, mut producer: Producer<Timed>, stop: Arc<AtomicBool>) {
    let mut buf = Vec::with_capacity(64);
    let mut rx = [0u8; 512];
    let mut next_hello = Instant::now();
    let mut hello_slot = 0;
    while !stop.load(Ordering::Acquire) {
        let slot = shared.slot.load(Ordering::Relaxed);
        let now = Instant::now();
        // A new slot is announced right away, so that Projekt follows the change.
        if now >= next_hello || slot != hello_slot {
            encode_control_hello(&mut buf, slot, crate::VERSION);
            let _ = socket.send_to(&buf, dest);
            next_hello = now + HELLO_PERIOD;
            hello_slot = slot;
        }
        match socket.recv_from(&mut rx) {
            Ok((n, _)) => {
                let Some((to, msg)) = decode_control_message(&rx[..n]) else { continue };
                // Messages for another slot (sent before a slot change) are dropped.
                if to != shared.slot.load(Ordering::Relaxed) {
                    continue;
                }
                let at_ns = shared.now_ns();
                shared.last_rx.store(at_ns + 1, Ordering::Release);
                if msg != ControlMessage::Ack {
                    // Full queue (audio thread stopped): the message is lost.
                    let _ = producer.push(Timed { at_ns, msg });
                }
            }
            // Timeout, or (Windows) a previous send that went unanswered.
            Err(_) => {}
        }
    }
}

/// Audio side: pops the received messages and turns them into MIDI events. No allocation, no lock.
pub struct ControlPlayer {
    consumer: Consumer<Timed>,
    shared: Arc<Shared>,
    /// Time of the previous block (start of the window spread over the current block).
    prev_ns: Option<u64>,
    /// Held notes: one bit per note, per channel.
    held: [u128; 16],
    /// Channels on which a note was started (they receive "All Notes Off" on release).
    note_channels: u16,
    connected: bool,
    slot: u8,
    /// Notes to release at the start of the next block (after a deactivation).
    release_pending: bool,
}

impl ControlPlayer {
    fn new(consumer: Consumer<Timed>, shared: Arc<Shared>) -> Self {
        let slot = shared.slot.load(Ordering::Relaxed);
        Self { consumer, shared, prev_ns: None, held: [0; 16], note_channels: 0, connected: false, slot, release_pending: false }
    }

    /// True if Projekt answered less than [`PROJEKT_TIMEOUT`] ago (as of the last block).
    pub fn connected(&self) -> bool {
        self.connected
    }

    /// True while at least one note is held.
    pub fn holds_notes(&self) -> bool {
        self.held.iter().any(|h| *h != 0)
    }

    /// One audio block: `emit(timing, message)` receives the MIDI events in time order, `timing`
    /// in samples from the start of the block (0..samples). Never emits `Ack` nor `Panic`: a panic
    /// becomes note offs followed by "All Notes Off" (CC 123) on the channels that had notes.
    pub fn process(&mut self, samples: u32, slot: u8, emit: impl FnMut(u32, ControlMessage)) {
        let now = self.shared.now_ns();
        self.process_at(now, samples, slot, emit);
    }

    /// [`ControlPlayer::process`] at a given instant (nanoseconds since the epoch), for tests.
    pub fn process_at(&mut self, now_ns: u64, samples: u32, slot: u8, mut emit: impl FnMut(u32, ControlMessage)) {
        let last = samples.saturating_sub(1);
        if self.release_pending || slot != self.slot {
            self.release_all(0, &mut emit);
            self.release_pending = false;
        }
        if slot != self.slot {
            self.slot = slot;
            self.shared.slot.store(slot, Ordering::Relaxed);
        }
        let window = self.prev_ns.filter(|p| now_ns > *p && now_ns - *p <= MAX_WINDOW_NS);
        let mut timing = 0;
        while let Some(t) = self.consumer.pop() {
            // Spread over the block in proportion of the arrival in the previous interval.
            if let Some(start) = window {
                let pos = t.at_ns.saturating_sub(start) as f64 / (now_ns - start) as f64;
                timing = timing.max(((pos * samples as f64) as u32).min(last));
            }
            self.play(timing, t.msg, &mut emit);
        }
        self.prev_ns = Some(now_ns);
        let rx = self.shared.last_rx.load(Ordering::Acquire);
        let connected = rx != 0 && now_ns.saturating_sub(rx - 1) < PROJEKT_TIMEOUT.as_nanos() as u64;
        if self.connected && !connected {
            self.release_all(timing, &mut emit);
        }
        self.connected = connected;
    }

    /// The host deactivates the plugin: events cannot be sent now, so the held notes are released
    /// at the start of the next block. The waiting messages are dropped.
    pub fn deactivate(&mut self) {
        while self.consumer.pop().is_some() {}
        self.release_pending = self.holds_notes() || self.note_channels != 0;
        self.prev_ns = None;
    }

    fn play(&mut self, timing: u32, msg: ControlMessage, emit: &mut impl FnMut(u32, ControlMessage)) {
        match msg {
            ControlMessage::Ack => {}
            ControlMessage::Panic => self.release_all(timing, emit),
            ControlMessage::Note { channel, note, velocity } => {
                let (c, bit) = ((channel & 0x0F) as usize, 1u128 << (note & 0x7F));
                if velocity == 0 {
                    // A note off for a note that is not held is still passed on (harmless).
                    self.held[c] &= !bit;
                } else {
                    self.held[c] |= bit;
                    self.note_channels |= 1 << c;
                }
                emit(timing, msg);
            }
            other => emit(timing, other),
        }
    }

    /// Note off for every held note, then "All Notes Off" on each channel that had a note.
    pub fn release_all(&mut self, timing: u32, emit: &mut impl FnMut(u32, ControlMessage)) {
        for channel in 0..16u8 {
            let mut bits = std::mem::take(&mut self.held[channel as usize]);
            while bits != 0 {
                let note = bits.trailing_zeros() as u8;
                bits &= bits - 1;
                emit(timing, ControlMessage::Note { channel, note, velocity: 0 });
            }
        }
        let channels = std::mem::take(&mut self.note_channels);
        for channel in (0..16u8).filter(|c| channels & (1 << c) != 0) {
            emit(timing, ControlMessage::Cc { channel, controller: ALL_NOTES_OFF, value: 0 });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osc::{decode_incoming, encode_control_message, Incoming};

    fn player() -> (ControlPlayer, Producer<Timed>, Arc<Shared>) {
        let shared = Arc::new(Shared { epoch: Instant::now(), slot: AtomicU8::new(1), last_rx: AtomicU64::new(0) });
        let (p, c) = channel::<Timed>(64);
        (ControlPlayer::new(c, shared.clone()), p, shared)
    }

    fn run(pl: &mut ControlPlayer, now_ns: u64, samples: u32) -> Vec<(u32, ControlMessage)> {
        let mut out = Vec::new();
        pl.process_at(now_ns, samples, 1, |t, m| out.push((t, m)));
        out
    }

    const MS: u64 = 1_000_000;
    const ON: ControlMessage = ControlMessage::Note { channel: 0, note: 60, velocity: 100 };
    const OFF: ControlMessage = ControlMessage::Note { channel: 0, note: 60, velocity: 0 };
    const CC123: ControlMessage = ControlMessage::Cc { channel: 0, controller: ALL_NOTES_OFF, value: 0 };

    #[test]
    fn spreads_messages_over_the_block_in_order() {
        let (mut pl, mut p, sh) = player();
        sh.last_rx.store(1, Ordering::Relaxed);
        assert_eq!(run(&mut pl, 10 * MS, 480), vec![]);
        let cc = |v| ControlMessage::Cc { channel: 0, controller: 20, value: v };
        // Window 10 ms .. 20 ms spread over 480 samples.
        for (at, v) in [(10 * MS, 1), (15 * MS, 2), (12 * MS, 3), (25 * MS, 4)] {
            p.push(Timed { at_ns: at, msg: cc(v) });
        }
        // Arrival times never go backwards, nor beyond the block.
        assert_eq!(run(&mut pl, 20 * MS, 480), vec![(0, cc(1)), (240, cc(2)), (240, cc(3)), (479, cc(4))]);
        // First block or host stall: start of the block.
        p.push(Timed { at_ns: 900 * MS, msg: cc(5) });
        assert_eq!(run(&mut pl, 1000 * MS, 480), vec![(0, cc(5))]);
    }

    #[test]
    fn notes_are_released_when_projekt_disappears() {
        let (mut pl, mut p, sh) = player();
        sh.last_rx.store(MS + 1, Ordering::Relaxed);
        p.push(Timed { at_ns: MS, msg: ON });
        assert_eq!(run(&mut pl, 2 * MS, 64), vec![(0, ON)]);
        assert!(pl.connected() && pl.holds_notes());
        assert_eq!(run(&mut pl, 4000 * MS, 64), vec![]);
        assert_eq!(run(&mut pl, 6100 * MS, 64), vec![(0, OFF), (0, CC123)]);
        assert!(!pl.connected() && !pl.holds_notes());
        assert_eq!(run(&mut pl, 6200 * MS, 64), vec![]);
    }

    #[test]
    fn panic_deactivation_and_slot_change_release_the_notes() {
        let (mut pl, mut p, sh) = player();
        sh.last_rx.store(1, Ordering::Relaxed);
        let other = ControlMessage::Note { channel: 2, note: 0, velocity: 1 };
        p.push(Timed { at_ns: 0, msg: ON });
        p.push(Timed { at_ns: 0, msg: other });
        p.push(Timed { at_ns: 0, msg: ControlMessage::Panic });
        let out = run(&mut pl, MS, 64);
        let ch2_off = ControlMessage::Note { channel: 2, note: 0, velocity: 0 };
        let ch2_all = ControlMessage::Cc { channel: 2, controller: ALL_NOTES_OFF, value: 0 };
        assert_eq!(out.iter().map(|e| e.1).collect::<Vec<_>>(), vec![ON, other, OFF, ch2_off, CC123, ch2_all]);

        // Deactivation: queued messages dropped, notes released at the next block.
        p.push(Timed { at_ns: MS, msg: ON });
        assert_eq!(run(&mut pl, 3 * MS, 64), vec![(0, ON)]);
        p.push(Timed { at_ns: 3 * MS, msg: ControlMessage::Cc { channel: 0, controller: 1, value: 1 } });
        pl.deactivate();
        assert_eq!(run(&mut pl, 4 * MS, 64), vec![(0, OFF), (0, CC123)]);

        // Slot change: released, and the network thread is told the new slot.
        p.push(Timed { at_ns: 4 * MS, msg: ON });
        run(&mut pl, 5 * MS, 64);
        let mut out = Vec::new();
        pl.process_at(6 * MS, 64, 3, |t, m| out.push((t, m)));
        assert_eq!(out, vec![(0, OFF), (0, CC123)]);
        assert_eq!(sh.slot.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn udp_hello_ack_and_messages() {
        let projekt = UdpSocket::bind("127.0.0.1:0").unwrap();
        projekt.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let (mut pl, th) = start_control_to(projekt.local_addr().unwrap(), 4).unwrap();
        let mut rx = [0u8; 256];
        let (n, from) = projekt.recv_from(&mut rx).unwrap();
        assert_eq!(from, th.local_addr());
        assert_eq!(decode_incoming(&rx[..n]), Some(Incoming::ControlHello { slot: 4, version: crate::VERSION.into() }));
        let mut b = Vec::new();
        // Another slot: ignored. Then an ack and a note for slot 4.
        encode_control_message(&mut b, 5, &ON);
        projekt.send_to(&b, from).unwrap();
        for m in [ControlMessage::Ack, ON] {
            encode_control_message(&mut b, 4, &m);
            projekt.send_to(&b, from).unwrap();
        }
        let mut got = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        while got.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
            pl.process(64, 4, |_, m| got.push(m));
        }
        assert_eq!(got, vec![ON]);
        assert!(pl.connected());
        // Slot change: a hello for the new slot is sent right away.
        pl.process(64, 6, |_, _| {});
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let (n, _) = projekt.recv_from(&mut rx).unwrap();
            if decode_incoming(&rx[..n]) == Some(Incoming::ControlHello { slot: 6, version: crate::VERSION.into() }) {
                break;
            }
            assert!(Instant::now() < deadline);
        }
    }
}
