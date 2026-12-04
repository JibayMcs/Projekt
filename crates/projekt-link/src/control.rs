//! Projekt to the Projekt Link Control plugins (contract version 5).
//!
//! The receiving thread records, per slot, the source address of the last
//! `/projekt/control/hello` ([`ControlSender::register`]) and acknowledges it. The engine sends
//! its messages through [`ControlSender::send`], from its own thread: a dedicated non-blocking
//! UDP socket, a lock held only to read the endpoint table, never any wait on the network.

use crate::state::SLOTS;
use projekt_link_core::ControlMessage;
use projekt_link_core::osc::encode_control_message;
use std::net::{SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub use projekt_link_core::control::ALL_NOTES_OFF;

/// A Control plugin is connected while its last hello is younger than this (it sends one every 2 s).
pub const CONTROL_TIMEOUT: Duration = Duration::from_secs(5);

/// A Control plugin seen on a slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlEndpoint {
    /// Source address of its hello: where its messages go.
    pub addr: SocketAddr,
    pub last_hello: Instant,
    pub version: String,
}

/// Why a message was not sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendError {
    /// No Control plugin announced itself on this slot for [`CONTROL_TIMEOUT`].
    NotConnected,
    /// Slot out of 1 to 16.
    BadSlot,
}

struct Inner {
    socket: Option<UdpSocket>,
    endpoints: Mutex<Vec<Option<ControlEndpoint>>>,
}

/// Cloneable handle to the Control plugins: endpoint table and sending socket.
#[derive(Clone)]
pub struct ControlSender {
    inner: Arc<Inner>,
}

impl std::fmt::Debug for ControlSender {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ControlSender").field("endpoints", &*self.endpoints()).finish()
    }
}

impl PartialEq for ControlSender {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Default for ControlSender {
    fn default() -> Self {
        Self::new()
    }
}

impl ControlSender {
    /// Opens the sending socket (non-blocking, 127.0.0.1). If it cannot be opened, nothing is
    /// ever sent but the table still works.
    pub fn new() -> Self {
        let socket = UdpSocket::bind(("127.0.0.1", 0)).ok().filter(|s| s.set_nonblocking(true).is_ok());
        Self { inner: Arc::new(Inner { socket, endpoints: Mutex::new(vec![None; SLOTS]) }) }
    }

    fn endpoints(&self) -> MutexGuard<'_, Vec<Option<ControlEndpoint>>> {
        self.inner.endpoints.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Records the hello of a Control plugin. A plugin that changes slot keeps its address:
    /// it is removed from its former slot.
    pub fn register(&self, slot: u8, addr: SocketAddr, version: &str, now: Instant) {
        if !(1..=SLOTS as u8).contains(&slot) {
            return;
        }
        let mut table = self.endpoints();
        for (i, e) in table.iter_mut().enumerate() {
            if i + 1 != slot as usize && e.as_ref().is_some_and(|e| e.addr == addr) {
                *e = None;
            }
        }
        table[slot as usize - 1] = Some(ControlEndpoint { addr, last_hello: now, version: version.to_string() });
    }

    /// The plugin of `slot` if its last hello is younger than [`CONTROL_TIMEOUT`] at `now`.
    pub fn endpoint_at(&self, slot: u8, now: Instant) -> Option<ControlEndpoint> {
        let table = self.endpoints();
        let e = table.get((slot as usize).checked_sub(1)?)?.as_ref()?;
        (now.saturating_duration_since(e.last_hello) < CONTROL_TIMEOUT).then(|| e.clone())
    }

    pub fn connected_at(&self, slot: u8, now: Instant) -> bool {
        self.endpoint_at(slot, now).is_some()
    }

    pub fn connected(&self, slot: u8) -> bool {
        self.connected_at(slot, Instant::now())
    }

    /// Slots with a connected Control plugin at `now`.
    pub fn connected_slots_at(&self, now: Instant) -> Vec<u8> {
        (1..=SLOTS as u8).filter(|s| self.connected_at(*s, now)).collect()
    }

    /// Sends `messages` to the Control plugin of `slot`. Never blocks: a datagram the system
    /// cannot take right away is dropped. Returns the number of datagrams handed to the system.
    pub fn send(&self, slot: u8, messages: &[ControlMessage]) -> Result<usize, SendError> {
        self.send_at(slot, messages, Instant::now())
    }

    pub fn send_at(&self, slot: u8, messages: &[ControlMessage], now: Instant) -> Result<usize, SendError> {
        if !(1..=SLOTS as u8).contains(&slot) {
            return Err(SendError::BadSlot);
        }
        let addr = self.endpoint_at(slot, now).ok_or(SendError::NotConnected)?.addr;
        let Some(socket) = self.inner.socket.as_ref() else { return Ok(0) };
        let mut buf = Vec::with_capacity(48);
        let mut sent = 0;
        for m in messages {
            encode_control_message(&mut buf, slot, m);
            if socket.send_to(&buf, addr).is_ok() {
                sent += 1;
            }
        }
        Ok(sent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_link_core::osc::decode_control_message;

    #[test]
    fn endpoints_by_slot_with_timeout() {
        let c = ControlSender::new();
        let t0 = Instant::now();
        let a: SocketAddr = "127.0.0.1:40001".parse().unwrap();
        let b: SocketAddr = "127.0.0.1:40002".parse().unwrap();
        assert!(!c.connected_at(1, t0));
        c.register(1, a, "0.1.0", t0);
        c.register(2, b, "0.1.0", t0);
        c.register(0, b, "0.1.0", t0);
        c.register(17, b, "0.1.0", t0);
        assert_eq!(c.connected_slots_at(t0), vec![1, 2]);
        assert!(c.connected_at(1, t0 + Duration::from_millis(4900)));
        assert!(!c.connected_at(1, t0 + CONTROL_TIMEOUT));
        // The plugin at `a` moves to slot 3.
        c.register(3, a, "0.1.0", t0);
        assert_eq!(c.connected_slots_at(t0), vec![2, 3]);
        assert_eq!(c.send_at(1, &[ControlMessage::Panic], t0), Err(SendError::NotConnected));
        assert_eq!(c.send_at(0, &[ControlMessage::Panic], t0), Err(SendError::BadSlot));
    }

    #[test]
    fn sends_to_the_registered_plugin() {
        let plugin = UdpSocket::bind("127.0.0.1:0").unwrap();
        plugin.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let c = ControlSender::new();
        c.register(5, plugin.local_addr().unwrap(), "0.1.0", Instant::now());
        let msgs = [ControlMessage::Cc { channel: 0, controller: 20, value: 64 }, ControlMessage::Panic];
        assert_eq!(c.send(5, &msgs), Ok(2));
        let mut rx = [0u8; 128];
        for m in msgs {
            let n = plugin.recv(&mut rx).unwrap();
            assert_eq!(decode_control_message(&rx[..n]), Some((5, m)));
        }
    }
}
