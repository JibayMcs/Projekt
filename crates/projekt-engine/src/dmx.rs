//! DMX over Ethernet (`output.dmx`): Art-Net 4 `ArtDmx` and sACN (ANSI E1.31) data packets,
//! the mapping of named channels to DMX slots, and the thread that sends them.
//!
//! The render thread only builds the slot values and hands them to [`DmxSender::submit`]: host
//! resolution, socket and sending live on the sender thread. It sends a changed frame at most
//! `rate` times per second and repeats an unchanged one every [`KEEP_ALIVE`], so that receivers
//! do not consider the source lost.

use std::collections::BTreeMap;
use std::hash::BuildHasher;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const ARTNET_PORT: u16 = 6454;
pub const SACN_PORT: u16 = 5568;
/// Slots of a DMX universe.
pub const UNIVERSE_SIZE: usize = 512;
/// Number of consecutive universes one mapping may fill.
pub const MAX_SPAN: usize = 64;
/// Delay after which an unchanged frame is sent again.
pub const KEEP_ALIVE: Duration = Duration::from_millis(800);
/// Fastest refresh of a full DMX universe, in frames per second.
pub const MAX_RATE: f32 = 44.0;
/// Delay before a destination that could not be prepared is tried again.
const RETRY: Duration = Duration::from_secs(2);
/// sACN option bit telling the receivers that the source stops sending the universe.
const STREAM_TERMINATED: u8 = 0x40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    ArtNet,
    Sacn,
}

impl Protocol {
    pub fn port(self) -> u16 {
        match self {
            Self::ArtNet => ARTNET_PORT,
            Self::Sacn => SACN_PORT,
        }
    }

    /// First and last valid universe numbers (Art-Net: the 15-bit Port-Address).
    pub fn universes(self) -> (u16, u16) {
        match self {
            Self::ArtNet => (0, 32767),
            Self::Sacn => (1, 63999),
        }
    }
}

/// Art-Net `ArtDmx` packet. The data is padded to an even length and cut at 512 slots.
pub fn artnet_packet(universe: u16, sequence: u8, slots: &[u8]) -> Vec<u8> {
    let slots = &slots[..slots.len().min(UNIVERSE_SIZE)];
    let length = slots.len().max(2).next_multiple_of(2);
    let mut p = Vec::with_capacity(18 + length);
    p.extend_from_slice(b"Art-Net\0");
    p.extend_from_slice(&0x5000u16.to_le_bytes()); // OpDmx
    p.extend_from_slice(&14u16.to_be_bytes()); // protocol version
    p.push(sequence);
    p.push(0); // physical input port
    p.push((universe & 0xff) as u8); // SubUni
    p.push(((universe >> 8) & 0x7f) as u8); // Net
    p.extend_from_slice(&(length as u16).to_be_bytes());
    p.extend_from_slice(slots);
    p.resize(18 + length, 0);
    p
}

/// What identifies an sACN source in each of its packets.
#[derive(Debug, Clone, Copy)]
pub struct SacnSource<'a> {
    /// Component identifier (a UUID), constant for the life of the source.
    pub cid: [u8; 16],
    pub name: &'a str,
    /// 0 to 200; 100 is the default of the standard.
    pub priority: u8,
}

/// sACN (E1.31) data packet with the DMX start code 0.
pub fn sacn_packet(source: &SacnSource<'_>, universe: u16, sequence: u8, options: u8, slots: &[u8]) -> Vec<u8> {
    let slots = &slots[..slots.len().min(UNIVERSE_SIZE)];
    let total = 126 + slots.len();
    // Flags (0x7) and length of a layer that starts at `offset` and runs to the end.
    let layer = |offset: usize| (0x7000u16 | (total - offset) as u16).to_be_bytes();
    let mut p = Vec::with_capacity(total);
    // Root layer.
    p.extend_from_slice(&0x0010u16.to_be_bytes()); // preamble size
    p.extend_from_slice(&0u16.to_be_bytes()); // post-amble size
    p.extend_from_slice(b"ASC-E1.17\0\0\0");
    p.extend_from_slice(&layer(16));
    p.extend_from_slice(&0x0000_0004u32.to_be_bytes()); // VECTOR_ROOT_E131_DATA
    p.extend_from_slice(&source.cid);
    // Framing layer.
    p.extend_from_slice(&layer(38));
    p.extend_from_slice(&0x0000_0002u32.to_be_bytes()); // VECTOR_E131_DATA_PACKET
    let mut name = [0u8; 64];
    let mut end = source.name.len().min(63);
    while !source.name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].copy_from_slice(&source.name.as_bytes()[..end]);
    p.extend_from_slice(&name);
    p.push(source.priority.min(200));
    p.extend_from_slice(&0u16.to_be_bytes()); // synchronization address: none
    p.push(sequence);
    p.push(options);
    p.extend_from_slice(&universe.to_be_bytes());
    // DMP layer.
    p.extend_from_slice(&layer(115));
    p.push(0x02); // VECTOR_DMP_SET_PROPERTY
    p.push(0xa1); // address and data type
    p.extend_from_slice(&0u16.to_be_bytes()); // first property address
    p.extend_from_slice(&1u16.to_be_bytes()); // address increment
    p.extend_from_slice(&(slots.len() as u16 + 1).to_be_bytes());
    p.push(0); // DMX start code
    p.extend_from_slice(slots);
    p
}

/// Multicast group of an sACN universe.
pub fn sacn_multicast(universe: u16) -> Ipv4Addr {
    let [high, low] = universe.to_be_bytes();
    Ipv4Addr::new(239, 255, high, low)
}

/// Where the channels go in the universes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patch {
    /// First slot used in the first universe, 1 to 512.
    pub address: u16,
    /// Last slot used in each universe, 1 to 512 (510 keeps RGB pixels whole).
    pub last_slot: u16,
    /// Two slots per channel, most significant byte first.
    pub sixteen_bit: bool,
}

impl Patch {
    fn width(&self) -> usize {
        if self.sixteen_bit { 2 } else { 1 }
    }

    /// Universe offset and slot index (from 0) of the channel number `index` (from 0).
    fn place(&self, index: usize) -> Option<(usize, usize)> {
        let width = self.width();
        let last = usize::from(self.last_slot).min(UNIVERSE_SIZE);
        let start = usize::from(self.address).clamp(1, UNIVERSE_SIZE) - 1;
        let first = last.saturating_sub(start) / width;
        if index < first {
            return Some((0, start + index * width));
        }
        let per_universe = last / width;
        let rest = index - first;
        let offset = 1 + rest.checked_div(per_universe)?;
        (offset < MAX_SPAN).then(|| (offset, (rest % per_universe) * width))
    }
}

/// Slot values built from channels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mapping {
    /// By universe offset from the first universe: 512 slots each.
    pub universes: BTreeMap<usize, Vec<u8>>,
    /// Channels that got no slot (unknown name, or beyond the last universe).
    pub ignored: usize,
}

/// Number `n` of a channel named `ch<n>` (from 1).
fn channel_number(name: &str) -> Option<usize> {
    let digits = name.strip_prefix("ch")?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|n| *n > 0)
}

/// Places the channels in the slots, values 0..1 scaled to 0..255 (or 0..65535). With
/// `by_name`, the channel `ch<n>` is the nth of the patch and the others are ignored;
/// otherwise the position in the list decides.
pub fn map_channels(channels: &[(String, f32)], by_name: bool, patch: Patch) -> Mapping {
    let mut mapping = Mapping::default();
    for (position, (name, value)) in channels.iter().enumerate() {
        let index = if by_name { channel_number(name).map(|n| n - 1) } else { Some(position) };
        let Some((universe, slot)) = index.and_then(|i| patch.place(i)) else {
            mapping.ignored += 1;
            continue;
        };
        let value = if value.is_nan() { 0.0 } else { value.clamp(0.0, 1.0) };
        let slots = mapping.universes.entry(universe).or_insert_with(|| vec![0; UNIVERSE_SIZE]);
        if patch.sixteen_bit {
            slots[slot..slot + 2].copy_from_slice(&((value * 65535.0).round() as u16).to_be_bytes());
        } else {
            slots[slot] = (value * 255.0).round() as u8;
        }
    }
    mapping
}

/// Slot values by absolute universe number.
pub type Frame = BTreeMap<u16, Vec<u8>>;

#[derive(Default)]
struct State {
    frame: Arc<Frame>,
    /// Incremented each time `frame` or `priority` changes.
    version: u64,
    rate: f32,
    priority: u8,
    stop: bool,
    destination: Option<String>,
    error: Option<String>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What the sender thread reports.
#[derive(Debug, Clone, Default)]
pub struct Status {
    /// Address the packets go to, once prepared.
    pub destination: Option<String>,
    pub error: Option<String>,
}

/// A DMX source: one destination and its sending thread. Dropping it stops the thread without
/// waiting for it (an sACN source first announces the end of its streams).
pub struct DmxSender {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl DmxSender {
    /// `host`: empty for Art-Net broadcast or sACN multicast, otherwise an address or a name,
    /// with an optional `:port`.
    pub fn start(protocol: Protocol, host: &str) -> Result<Self, String> {
        let shared = Arc::new(Shared::default());
        let worker = shared.clone();
        let host = host.trim().to_string();
        let thread = std::thread::Builder::new()
            .name("projekt-dmx".into())
            .spawn(move || run(&worker, protocol, &host))
            .map_err(|e| projekt_i18n::t!("node.output.dmx.error.socket", e = e))?;
        Ok(Self { shared, thread: Some(thread) })
    }

    /// Replaces the frame to send. Never waits for the network.
    pub fn submit(&self, frame: Frame, rate: f32, priority: u8) {
        let mut state = self.shared.lock();
        state.rate = rate;
        if state.version == 0 || *state.frame != frame || state.priority != priority {
            state.frame = Arc::new(frame);
            state.priority = priority;
            state.version += 1;
            self.shared.wake.notify_one();
        }
    }

    pub fn status(&self) -> Status {
        let state = self.shared.lock();
        Status { destination: state.destination.clone(), error: state.error.clone() }
    }

    fn request_stop(&self) {
        self.shared.lock().stop = true;
        self.shared.wake.notify_one();
    }

    /// Stops the thread and waits for its last packets.
    pub fn stop(mut self) {
        self.request_stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for DmxSender {
    fn drop(&mut self) {
        self.request_stop();
    }
}

/// Fixed destination, or `None` for the sACN multicast group of each universe.
fn resolve(protocol: Protocol, host: &str) -> Result<Option<SocketAddr>, String> {
    let port = protocol.port();
    if host.is_empty() {
        return Ok((protocol == Protocol::ArtNet).then(|| SocketAddr::from((Ipv4Addr::BROADCAST, port))));
    }
    if let Ok(address) = host.parse::<SocketAddr>() {
        return Ok(Some(address));
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(Some(SocketAddr::new(ip, port)));
    }
    let (name, port) = match host.rsplit_once(':').and_then(|(n, p)| Some((n, p.parse().ok()?))) {
        Some(split) => split,
        None => (host, port),
    };
    (name, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .map(Some)
        .ok_or_else(|| projekt_i18n::t!("node.output.dmx.error.host", host = host))
}

fn open(protocol: Protocol, host: &str) -> Result<(UdpSocket, Option<SocketAddr>), String> {
    let target = resolve(protocol, host)?;
    let bind = if target.is_some_and(|t| t.is_ipv6()) { "[::]:0" } else { "0.0.0.0:0" };
    let socket = UdpSocket::bind(bind)
        .and_then(|s| {
            if target.is_none_or(|t| t.is_ipv4()) {
                s.set_broadcast(true)?;
            }
            Ok(s)
        })
        .map_err(|e| projekt_i18n::t!("node.output.dmx.error.socket", e = e))?;
    Ok((socket, target))
}

/// Random version 4 UUID (the standard library seeds `RandomState` randomly).
fn random_cid() -> [u8; 16] {
    let mut cid = [0u8; 16];
    for half in cid.as_chunks_mut::<8>().0 {
        let random = std::collections::hash_map::RandomState::new().hash_one(std::process::id());
        half.copy_from_slice(&random.to_be_bytes());
    }
    cid[6] = (cid[6] & 0x0f) | 0x40;
    cid[8] = (cid[8] & 0x3f) | 0x80;
    cid
}

/// Sends every universe of the frame; returns the last failure.
fn send_frame(
    socket: &UdpSocket,
    target: Option<SocketAddr>,
    source: Option<&SacnSource<'_>>,
    frame: &Frame,
    sequence: u8,
    options: u8,
) -> Option<std::io::Error> {
    let mut failure = None;
    for (&universe, slots) in frame {
        let packet = match source {
            Some(source) => sacn_packet(source, universe, sequence, options, slots),
            None => artnet_packet(universe, sequence, slots),
        };
        let target = target.unwrap_or_else(|| SocketAddr::from((sacn_multicast(universe), SACN_PORT)));
        if let Err(e) = socket.send_to(&packet, target) {
            failure = Some(e);
        }
    }
    failure
}

/// Body of the sender thread.
fn run(shared: &Shared, protocol: Protocol, host: &str) {
    let (socket, target) = loop {
        match open(protocol, host) {
            Ok(opened) => break opened,
            Err(message) => {
                let mut state = shared.lock();
                state.error = Some(message);
                let (state, _) = shared.wake.wait_timeout_while(state, RETRY, |s| !s.stop).unwrap_or_else(|e| e.into_inner());
                if state.stop {
                    return;
                }
            }
        }
    };
    {
        let mut state = shared.lock();
        state.error = None;
        state.destination = Some(match target {
            Some(t) => t.to_string(),
            None => projekt_i18n::t!("node.output.dmx.info.multicast"),
        });
    }
    let cid = random_cid();
    // Zero disables the Art-Net sequence check, so the counter runs from 1 to 255.
    let mut sequence = 0u8;
    let next = |s: u8| if s == u8::MAX { 1 } else { s + 1 };
    let mut sent: Option<(Instant, u64, Arc<Frame>, u8)> = None;
    loop {
        let (frame, version, priority) = {
            let mut state = shared.lock();
            loop {
                if state.stop {
                    drop(state);
                    // E1.31 asks for three packets with the termination bit.
                    if let (Protocol::Sacn, Some((_, _, frame, priority))) = (protocol, &sent) {
                        let source = SacnSource { cid, name: "Projekt", priority: *priority };
                        for _ in 0..3 {
                            sequence = next(sequence);
                            send_frame(&socket, target, Some(&source), frame, sequence, STREAM_TERMINATED);
                        }
                    }
                    return;
                }
                if state.version == 0 {
                    state = shared.wake.wait(state).unwrap_or_else(|e| e.into_inner());
                    continue;
                }
                let interval = Duration::from_secs_f32(1.0 / state.rate.clamp(1.0, MAX_RATE));
                let due = sent.as_ref().map(|(at, version, ..)| {
                    *at + if *version == state.version { KEEP_ALIVE.max(interval) } else { interval }
                });
                let wait = due.map_or(Duration::ZERO, |d| d.saturating_duration_since(Instant::now()));
                if wait.is_zero() {
                    break;
                }
                state = shared.wake.wait_timeout(state, wait).unwrap_or_else(|e| e.into_inner()).0;
            }
            (state.frame.clone(), state.version, state.priority)
        };
        let at = Instant::now();
        sequence = next(sequence);
        let source = (protocol == Protocol::Sacn).then_some(SacnSource { cid, name: "Projekt", priority });
        let failure = send_frame(&socket, target, source.as_ref(), &frame, sequence, 0);
        shared.lock().error = failure.map(|e| projekt_i18n::t!("node.output.dmx.error.send", e = e));
        sent = Some((at, version, frame, priority));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(values: &[(&str, f32)]) -> Vec<(String, f32)> {
        values.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }

    const PATCH: Patch = Patch { address: 1, last_slot: 512, sixteen_bit: false };

    #[test]
    fn artnet_packet_bytes() {
        assert_eq!(
            artnet_packet(0x1234, 7, &[1, 2, 255]),
            [
                b'A', b'r', b't', b'-', b'N', b'e', b't', 0, // ID
                0x00, 0x50, // OpCode, low byte first
                0x00, 0x0e, // protocol version 14
                0x07, 0x00, // sequence, physical
                0x34, 0x12, // SubUni, Net
                0x00, 0x04, // length, padded to even
                1, 2, 255, 0,
            ]
        );
        let full = artnet_packet(1, 1, &[9; 600]);
        assert_eq!(full.len(), 18 + 512);
        assert_eq!(full[16..18], [0x02, 0x00]);
    }

    #[test]
    fn sacn_packet_bytes() {
        let cid = [0xab; 16];
        let source = SacnSource { cid, name: "Projekt", priority: 100 };
        let p = sacn_packet(&source, 0x0102, 9, 0, &[7; 512]);
        assert_eq!(p.len(), 638);
        assert_eq!(p[0..4], [0x00, 0x10, 0x00, 0x00]);
        assert_eq!(&p[4..16], b"ASC-E1.17\0\0\0");
        assert_eq!(p[16..22], [0x72, 0x6e, 0, 0, 0, 4]);
        assert_eq!(p[22..38], cid);
        assert_eq!(p[38..44], [0x72, 0x58, 0, 0, 0, 2]);
        assert_eq!(&p[44..51], b"Projekt");
        assert!(p[51..108].iter().all(|&b| b == 0));
        // Priority, synchronization address, sequence, options, universe.
        assert_eq!(p[108..115], [100, 0, 0, 9, 0, 0x01, 0x02]);
        // DMP layer: length, vector, type, first address, increment, count, start code.
        assert_eq!(p[115..126], [0x72, 0x0b, 0x02, 0xa1, 0, 0, 0, 1, 0x02, 0x01, 0]);
        assert!(p[126..].iter().all(|&b| b == 7));
        assert_eq!(sacn_multicast(0x0102), Ipv4Addr::new(239, 255, 1, 2));
    }

    #[test]
    fn channels_by_order_with_clamping_and_address() {
        let channels = named(&[("r1", 0.0), ("g1", 0.5), ("b1", 2.0), ("r2", -1.0), ("g2", f32::NAN), ("b2", 1.0)]);
        let m = map_channels(&channels, false, Patch { address: 10, ..PATCH });
        assert_eq!(m.ignored, 0);
        assert_eq!(m.universes[&0][9..15], [0, 128, 255, 0, 0, 255]);
        assert_eq!(m.universes[&0].len(), 512);
        assert_eq!(m.universes[&0][0..9], [0; 9]);
    }

    #[test]
    fn channels_by_name() {
        let channels = named(&[("ch3", 1.0), ("ch1", 0.2), ("level", 1.0), ("ch0", 1.0), ("ch+2", 1.0), ("ch513", 1.0)]);
        let m = map_channels(&channels, true, PATCH);
        assert_eq!(m.ignored, 3);
        assert_eq!(m.universes[&0][0..4], [51, 0, 255, 0]);
        assert_eq!(m.universes[&1][0], 255);
    }

    #[test]
    fn sixteen_bit_uses_two_slots() {
        let m = map_channels(&named(&[("a", 0.5), ("b", 1.0)]), false, Patch { sixteen_bit: true, ..PATCH });
        assert_eq!(m.universes[&0][0..5], [0x80, 0x00, 0xff, 0xff, 0]);
        let m = map_channels(&named(&[("ch2", 1.0)]), true, Patch { sixteen_bit: true, ..PATCH });
        assert_eq!(m.universes[&0][0..5], [0, 0, 0xff, 0xff, 0]);
    }

    #[test]
    fn overflow_continues_on_the_next_universe() {
        let channels: Vec<(String, f32)> = (0..600).map(|i| (format!("c{i}"), 1.0)).collect();
        let m = map_channels(&channels, false, Patch { last_slot: 510, ..PATCH });
        assert_eq!(m.universes.len(), 2);
        assert_eq!(m.universes[&0][508..512], [255, 255, 0, 0]);
        assert_eq!(m.universes[&1][89..91], [255, 0]);
        // A 16-bit channel is never split between two universes.
        let m = map_channels(&channels[..3], false, Patch { address: 510, last_slot: 512, sixteen_bit: true });
        assert_eq!(m.universes[&0][509..512], [255, 255, 0]);
        assert_eq!(m.universes[&1][0..4], [255; 4]);
        // Too far: dropped and counted.
        let m = map_channels(&channels[..3], false, Patch { last_slot: 1, sixteen_bit: true, ..PATCH });
        assert_eq!((m.universes.len(), m.ignored), (0, 3));
    }

    #[test]
    fn destination_parsing() {
        assert_eq!(resolve(Protocol::ArtNet, "").unwrap(), Some("255.255.255.255:6454".parse().unwrap()));
        assert_eq!(resolve(Protocol::Sacn, "").unwrap(), None);
        assert_eq!(resolve(Protocol::Sacn, "10.0.0.5").unwrap(), Some("10.0.0.5:5568".parse().unwrap()));
        assert_eq!(resolve(Protocol::ArtNet, "127.0.0.1:7000").unwrap(), Some("127.0.0.1:7000".parse().unwrap()));
    }

    fn receiver() -> (UdpSocket, String) {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let host = socket.local_addr().unwrap().to_string();
        (socket, host)
    }

    fn receive(socket: &UdpSocket) -> Vec<u8> {
        let mut buffer = [0u8; 700];
        let n = socket.recv(&mut buffer).expect("a packet");
        buffer[..n].to_vec()
    }

    #[test]
    fn artnet_reaches_a_local_socket_and_is_kept_alive() {
        let (socket, host) = receiver();
        let sender = DmxSender::start(Protocol::ArtNet, &host).unwrap();
        sender.submit(Frame::from([(3, vec![42; 512])]), 40.0, 100);
        let first = receive(&socket);
        assert_eq!(first, artnet_packet(3, 1, &[42; 512]));
        // Nothing new: the same data comes back with the next sequence number.
        assert_eq!(receive(&socket), artnet_packet(3, 2, &[42; 512]));
        assert_eq!(sender.status().error, None);
        sender.stop();
    }

    #[test]
    fn sacn_announces_the_end_of_its_stream() {
        let (socket, host) = receiver();
        let sender = DmxSender::start(Protocol::Sacn, &host).unwrap();
        sender.submit(Frame::from([(1, vec![5; 512])]), 40.0, 120);
        let first = receive(&socket);
        assert_eq!((first.len(), first[108], first[112], first[126]), (638, 120, 0, 5));
        sender.stop();
        let mut terminated = 0;
        while terminated < 3 {
            let p = receive(&socket);
            assert_eq!(p[22..38], first[22..38], "the CID stays the same");
            terminated += usize::from(p[112] == STREAM_TERMINATED);
        }
    }

    #[test]
    fn the_rate_bounds_the_packets() {
        let (socket, host) = receiver();
        let sender = DmxSender::start(Protocol::ArtNet, &host).unwrap();
        sender.submit(Frame::from([(0, vec![0; 512])]), 5.0, 100);
        receive(&socket);
        let start = Instant::now();
        // Many changes in a row: only the last one leaves, one interval (200 ms) later.
        for value in 1..=50 {
            sender.submit(Frame::from([(0, vec![value; 512])]), 5.0, 100);
        }
        assert_eq!(receive(&socket)[18], 50);
        assert!(start.elapsed() >= Duration::from_millis(150), "{:?}", start.elapsed());
        sender.stop();
    }
}
