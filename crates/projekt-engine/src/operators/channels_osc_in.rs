//! `channels.osc_in`: listens on a UDP port and publishes every OSC address received as a
//! channel (`/fader/1` becomes `fader_1`). The first argument of a message gives the channel,
//! the next ones `<name>_2`, `<name>_3`... Messages without argument give 1 (a "bang").
//!
//! Reception runs on its own thread (read timeout of [`POLL`], so it can stop); the render
//! thread only drains a queue with `try_lock`, it never waits for the network. The ports of
//! Projekt Link and of the MCP server are refused: see [`FORBIDDEN_PORTS`].
//!
//! The port listens on this machine only (127.0.0.1) unless the `network` parameter is set,
//! which listens on every interface (a tablet on the local network). A port that cannot be
//! opened is tried again every [`RETRY`], not on every evaluation.

use std::collections::BTreeMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rosc::{OscPacket, OscType};

use crate::{Context, OpResult, Operator, operator};

/// Ports used by Projekt Link and by the MCP server of the user: never opened by a node.
pub const FORBIDDEN_PORTS: [u16; 2] = [47810, 47811];

/// Read timeout of the reception thread: the delay it needs to notice a stop request.
const POLL: Duration = Duration::from_millis(50);

/// Delay before a port that could not be opened is tried again (shared with `channels.osc_out`).
pub const RETRY: Duration = Duration::from_secs(2);

/// Maximum number of values waiting between two evaluations (the oldest are dropped).
const QUEUE_LIMIT: usize = 4096;

/// Maximum number of distinct channels kept by a node.
const CHANNEL_LIMIT: usize = 1024;

/// True if the port must never be opened.
pub fn is_forbidden(port: u16) -> bool {
    FORBIDDEN_PORTS.contains(&port)
}

/// Channel name of an OSC address: leading `/` removed, every other character that is not a
/// letter, a digit or `_` replaced by `_` (`/fader/1` gives `fader_1`).
pub fn channel_name(address: &str) -> String {
    address
        .trim_start_matches('/')
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect()
}

/// Numeric value of an OSC argument, if it has one.
pub fn argument_value(arg: &OscType) -> Option<f32> {
    match arg {
        OscType::Float(f) => Some(*f),
        OscType::Double(d) => Some(*d as f32),
        OscType::Int(i) => Some(*i as f32),
        OscType::Long(l) => Some(*l as f32),
        OscType::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

/// A value received: address, argument index and value.
pub type Received = (String, usize, f32);

/// Flattens a packet (bundles included) into values.
pub fn collect(packet: &OscPacket, out: &mut Vec<Received>) {
    match packet {
        OscPacket::Message(m) => {
            if m.args.is_empty() {
                out.push((m.addr.clone(), 0, 1.0));
            }
            for (i, arg) in m.args.iter().enumerate() {
                if let Some(v) = argument_value(arg) {
                    out.push((m.addr.clone(), i, v));
                }
            }
        }
        OscPacket::Bundle(b) => b.content.iter().for_each(|p| collect(p, out)),
    }
}

/// True if the address starts with the filter (an empty filter accepts everything; a missing
/// leading `/` in the filter is added).
pub fn accepts(filter: &str, address: &str) -> bool {
    let filter = filter.trim();
    filter.is_empty() || address.starts_with(filter) || (!filter.starts_with('/') && address.strip_prefix('/').is_some_and(|a| a.starts_with(filter)))
}

/// Name of the channel for argument `index` of an address.
pub fn argument_channel(address: &str, index: usize) -> String {
    let base = channel_name(address);
    if index == 0 { base } else { format!("{base}_{}", index + 1) }
}

/// UDP reception thread of a port.
pub struct Listener {
    port: u16,
    /// True if listening on every interface, false for this machine only.
    network: bool,
    #[allow(dead_code)]
    local: SocketAddr,
    queue: Arc<Mutex<Vec<Received>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    /// Binds `port` on this machine only (`127.0.0.1`), or on every interface (`0.0.0.0`) when
    /// `network` is set (0: ephemeral port, for tests), and starts the thread.
    pub fn bind(port: u16, network: bool) -> Result<Self, String> {
        if is_forbidden(port) {
            return Err(projekt_i18n::t!("node.channels.osc_in.error.forbidden_port", port = port));
        }
        let address = if network { "0.0.0.0" } else { "127.0.0.1" };
        let socket = UdpSocket::bind((address, port))
            .map_err(|e| projekt_i18n::t!("node.channels.osc_in.error.bind", port = port, e = e))?;
        socket.set_read_timeout(Some(POLL)).map_err(|e| e.to_string())?;
        let local = socket.local_addr().map_err(|e| e.to_string())?;
        let queue = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (q, s) = (queue.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("projekt-osc-in".into())
            .spawn(move || receive(socket, q, s))
            .map_err(|e| e.to_string())?;
        Ok(Self { port, network, local, queue, stop, thread: Some(thread) })
    }

    /// Port requested at the binding.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Port and scope (every interface or this machine only) of the binding.
    fn scope(&self) -> (u16, bool) {
        (self.port, self.network)
    }

    /// Address actually listened to (useful with port 0).
    #[allow(dead_code)]
    pub fn local_addr(&self) -> SocketAddr {
        self.local
    }

    /// Values received since the last call, without waiting (empty if the thread holds the queue).
    pub fn drain(&self) -> Vec<Received> {
        match self.queue.try_lock() {
            Ok(mut q) => std::mem::take(&mut *q),
            Err(_) => Vec::new(),
        }
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn receive(socket: UdpSocket, queue: Arc<Mutex<Vec<Received>>>, stop: Arc<AtomicBool>) {
    let mut buf = vec![0u8; 65535];
    while !stop.load(Ordering::Relaxed) {
        let Ok((n, _)) = socket.recv_from(&mut buf) else { continue };
        let Ok((_, packet)) = rosc::decoder::decode_udp(&buf[..n]) else { continue };
        let mut values = Vec::new();
        collect(&packet, &mut values);
        if values.is_empty() {
            continue;
        }
        if let Ok(mut q) = queue.lock() {
            q.extend(values);
            if q.len() > QUEUE_LIMIT {
                let excess = q.len() - QUEUE_LIMIT;
                q.drain(..excess);
            }
        }
    }
}

#[derive(Default)]
struct OscIn {
    listener: Option<Listener>,
    /// Last failed binding: its scope, when it happened and the error. Not retried before [`RETRY`].
    failure: Option<((u16, bool), Instant, String)>,
    filter: String,
    values: BTreeMap<String, f32>,
    published: bool,
}

impl Operator for OscIn {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let raw = ctx.params.int("port");
        let port = u16::try_from(raw).ok().filter(|p| *p != 0).ok_or_else(|| projekt_i18n::t!("node.channels.osc_in.error.bind", port = raw, e = "invalid port"))?;
        if is_forbidden(port) {
            self.listener = None;
            return Err(projekt_i18n::t!("node.channels.osc_in.error.forbidden_port", port = port));
        }
        let scope = (port, ctx.params.bool("network"));
        if self.listener.as_ref().map(Listener::scope) != Some(scope) {
            self.listener = None;
            self.values.clear();
            self.published = false;
            let now = Instant::now();
            if let Some((failed, at, message)) = &self.failure {
                if *failed == scope && now.saturating_duration_since(*at) < RETRY {
                    return Err(message.clone());
                }
            }
            match Listener::bind(scope.0, scope.1) {
                Ok(listener) => {
                    self.failure = None;
                    self.listener = Some(listener);
                }
                Err(message) => {
                    self.failure = Some((scope, now, message.clone()));
                    return Err(message);
                }
            }
        }
        let filter = ctx.params.text("filter");
        if filter != self.filter {
            self.filter = filter;
            self.values.clear();
            self.published = false;
        }
        let mut news = false;
        for (address, index, value) in self.listener.as_ref().map(Listener::drain).unwrap_or_default() {
            if !accepts(&self.filter, &address) {
                continue;
            }
            let name = argument_channel(&address, index);
            if name.is_empty() || (self.values.len() >= CHANNEL_LIMIT && !self.values.contains_key(&name)) {
                continue;
            }
            self.values.insert(name, value);
            news = true;
        }
        if !news && self.published {
            return Ok(OpResult::Unchanged);
        }
        self.published = true;
        Ok(OpResult::Channels(self.values.iter().map(|(k, v)| (k.clone(), *v)).collect()))
    }

    fn info(&self) -> Option<String> {
        self.listener.as_ref().map(|l| projekt_i18n::t!("node.channels.osc_in.info.listening", port = l.port()))
    }
}

operator!("channels.osc_in", OscIn);

#[cfg(test)]
mod tests {
    use super::*;
    use rosc::{OscBundle, OscMessage, OscTime};

    fn message(addr: &str, args: Vec<OscType>) -> OscPacket {
        OscPacket::Message(OscMessage { addr: addr.into(), args })
    }

    #[test]
    fn address_becomes_channel_name() {
        assert_eq!(channel_name("/fader/1"), "fader_1");
        assert_eq!(channel_name("/a/b-c.d"), "a_b_c_d");
        assert_eq!(argument_channel("/xy", 1), "xy_2");
    }

    #[test]
    fn prefix_filter() {
        assert!(accepts("", "/fader/1"));
        assert!(accepts("/fader", "/fader/1"));
        assert!(accepts("fader", "/fader/1"));
        assert!(!accepts("/knob", "/fader/1"));
    }

    #[test]
    fn packets_are_flattened_with_numeric_arguments_only() {
        let bundle = OscPacket::Bundle(OscBundle {
            timetag: OscTime { seconds: 0, fractional: 1 },
            content: vec![
                message("/a", vec![OscType::Int(2), OscType::String("x".into()), OscType::Bool(true)]),
                message("/bang", vec![]),
            ],
        });
        let mut out = Vec::new();
        collect(&bundle, &mut out);
        assert_eq!(out, vec![("/a".into(), 0, 2.0), ("/a".into(), 2, 1.0), ("/bang".into(), 0, 1.0)]);
    }

    #[test]
    fn forbidden_ports_are_refused() {
        assert!(is_forbidden(47810) && is_forbidden(47811) && !is_forbidden(9000));
        for port in FORBIDDEN_PORTS {
            let err = Listener::bind(port, false).err().expect("must be refused");
            assert!(err.contains(&port.to_string()), "{err}");
        }
    }

    #[test]
    fn receives_a_message_on_an_ephemeral_port() {
        let listener = Listener::bind(0, false).unwrap();
        let port = listener.local_addr().port();
        assert!(!is_forbidden(port));
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        let bytes = rosc::encoder::encode(&message("/fader/1", vec![OscType::Float(0.25)])).unwrap();
        socket.send_to(&bytes, ("127.0.0.1", port)).unwrap();
        let mut got = Vec::new();
        for _ in 0..100 {
            got.extend(listener.drain());
            if !got.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(got, vec![("/fader/1".to_string(), 0, 0.25)]);
    }
}
