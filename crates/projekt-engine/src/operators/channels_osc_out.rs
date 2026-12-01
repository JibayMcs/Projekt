//! `channels.osc_out`: sends the channels of its input as OSC messages (`<prefix>/<channel>`,
//! one float argument) to a host and a UDP port, only when a value changed since the last
//! message, and at most `max_rate` times per second. The channels are passed through to the
//! output. The ports of Projekt Link and of the MCP server are refused.
//!
//! A host name is resolved when the `host` or `port` parameter changes (a numeric address
//! never waits).

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

use rosc::{OscMessage, OscPacket, OscType};

use super::channels_osc_in::is_forbidden;
use crate::{Context, OpResult, Operator, operator};

/// Address of a channel: the prefix (with a leading `/` and no trailing one) then the name.
pub fn address(prefix: &str, channel: &str) -> String {
    let prefix = prefix.trim().trim_matches('/');
    if prefix.is_empty() { format!("/{channel}") } else { format!("/{prefix}/{channel}") }
}

/// UDP sender towards a destination, remembering what it sent last.
pub struct Sender {
    socket: UdpSocket,
    target: SocketAddr,
    last: BTreeMap<String, f32>,
    last_pass: Option<Instant>,
}

impl Sender {
    pub fn new(target: SocketAddr) -> Result<Self, String> {
        if is_forbidden(target.port()) {
            return Err(projekt_i18n::t!("node.channels.osc_out.error.forbidden_port", port = target.port()));
        }
        let bind = if target.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" };
        let socket = UdpSocket::bind(bind).map_err(|e| projekt_i18n::t!("node.channels.osc_out.error.socket", e = e))?;
        socket.set_nonblocking(true).map_err(|e| e.to_string())?;
        Ok(Self { socket, target, last: BTreeMap::new(), last_pass: None })
    }

    pub fn target(&self) -> SocketAddr {
        self.target
    }

    /// Sends the channels whose value differs from the last one sent; returns how many
    /// messages left. Does nothing if the previous pass is less than `1 / max_rate` old.
    pub fn send_changed(&mut self, prefix: &str, channels: &[(String, f32)], max_rate: f32, now: Instant) -> usize {
        let interval = Duration::from_secs_f32(1.0 / max_rate.max(0.001));
        if self.last_pass.is_some_and(|t| now.saturating_duration_since(t) < interval) {
            return 0;
        }
        let mut sent = 0;
        for (name, value) in channels {
            if !value.is_finite() || self.last.get(name) == Some(value) {
                continue;
            }
            let packet = OscPacket::Message(OscMessage { addr: address(prefix, name), args: vec![OscType::Float(*value)] });
            let Ok(bytes) = rosc::encoder::encode(&packet) else { continue };
            // A refused or lost datagram is not retried: the value is sent again when it changes.
            let _ = self.socket.send_to(&bytes, self.target);
            self.last.insert(name.clone(), *value);
            sent += 1;
        }
        if sent > 0 {
            self.last_pass = Some(now);
        }
        sent
    }
}

/// Destination of the node: numeric address without waiting, name resolved otherwise.
fn resolve(host: &str, port: u16) -> Result<SocketAddr, String> {
    let host = host.trim();
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, port));
    }
    (host, port)
        .to_socket_addrs()
        .ok()
        .and_then(|mut a| a.next())
        .ok_or_else(|| projekt_i18n::t!("node.channels.osc_out.error.host", host = host))
}

#[derive(Default)]
struct OscOut {
    sender: Option<Sender>,
    /// Destination parameters the sender was built for.
    built_for: Option<(String, u16)>,
}

impl Operator for OscOut {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let host = ctx.params.text("host");
        let raw = ctx.params.int("port");
        let port = u16::try_from(raw).ok().filter(|p| *p != 0).ok_or_else(|| projekt_i18n::t!("node.channels.osc_out.error.host", host = format!("{host}:{raw}")))?;
        if is_forbidden(port) {
            self.sender = None;
            self.built_for = None;
            return Err(projekt_i18n::t!("node.channels.osc_out.error.forbidden_port", port = port));
        }
        if self.built_for.as_ref() != Some(&(host.clone(), port)) {
            self.sender = None;
            self.sender = Some(Sender::new(resolve(&host, port)?)?);
            self.built_for = Some((host, port));
        }
        let channels = ctx.channels("input").to_vec();
        if let Some(sender) = self.sender.as_mut() {
            sender.send_changed(&ctx.params.text("prefix"), &channels, ctx.params.float("max_rate"), Instant::now());
        }
        Ok(OpResult::Channels(channels))
    }

    fn info(&self) -> Option<String> {
        self.sender.as_ref().map(|s| {
            projekt_i18n::t!("node.channels.osc_out.info.sending", host = s.target().ip(), port = s.target().port())
        })
    }
}

operator!("channels.osc_out", OscOut);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operators::channels_osc_in::Listener;

    fn wait_for(listener: &Listener, count: usize) -> Vec<(String, usize, f32)> {
        let mut got = Vec::new();
        for _ in 0..150 {
            got.extend(listener.drain());
            if got.len() >= count {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        got
    }

    #[test]
    fn address_building() {
        assert_eq!(address("/projekt", "a"), "/projekt/a");
        assert_eq!(address("projekt/", "a"), "/projekt/a");
        assert_eq!(address("", "a"), "/a");
    }

    #[test]
    fn forbidden_destination_is_refused() {
        for port in [47810, 47811] {
            let addr = SocketAddr::from(([127, 0, 0, 1], port));
            assert!(Sender::new(addr).is_err());
        }
    }

    #[test]
    fn round_trip_osc_out_to_osc_in_on_an_ephemeral_port() {
        let listener = Listener::bind(0).unwrap();
        let target = SocketAddr::from(([127, 0, 0, 1], listener.local_addr().port()));
        let mut sender = Sender::new(target).unwrap();
        let t0 = Instant::now();
        let channels = vec![("fader_1".to_string(), 0.5), ("fader_2".to_string(), 1.0)];
        assert_eq!(sender.send_changed("/projekt", &channels, 1000.0, t0), 2);
        let got = wait_for(&listener, 2);
        assert!(got.contains(&("/projekt/fader_1".to_string(), 0, 0.5)), "{got:?}");
        assert!(got.contains(&("/projekt/fader_2".to_string(), 0, 1.0)), "{got:?}");

        // Nothing changed: nothing is sent. One value changed: only that one.
        let later = t0 + Duration::from_secs(1);
        assert_eq!(sender.send_changed("/projekt", &channels, 1000.0, later), 0);
        let channels = vec![("fader_1".to_string(), 0.75), ("fader_2".to_string(), 1.0)];
        assert_eq!(sender.send_changed("/projekt", &channels, 1000.0, later), 1);
        assert_eq!(wait_for(&listener, 1), vec![("/projekt/fader_1".to_string(), 0, 0.75)]);
    }

    #[test]
    fn maximum_rate_delays_changes() {
        let listener = Listener::bind(0).unwrap();
        let mut sender = Sender::new(SocketAddr::from(([127, 0, 0, 1], listener.local_addr().port()))).unwrap();
        let t0 = Instant::now();
        assert_eq!(sender.send_changed("/p", &[("a".into(), 1.0)], 10.0, t0), 1);
        // 10 Hz: 100 ms between two passes; the change waits, then goes out.
        assert_eq!(sender.send_changed("/p", &[("a".into(), 2.0)], 10.0, t0 + Duration::from_millis(50)), 0);
        assert_eq!(sender.send_changed("/p", &[("a".into(), 2.0)], 10.0, t0 + Duration::from_millis(150)), 1);
    }
}
