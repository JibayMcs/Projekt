//! WebSocket client on its own thread (`channels.websocket_in`, `output.websocket`).
//!
//! The thread connects, hands every received message to a callback, sends the last message
//! given by [`WsClient::submit`] at most `rate` times per second, and reconnects every
//! [`RETRY`] after a failure. A connection silent for [`SILENCE`] (pings included) is
//! considered lost. The render thread only uses `try_lock`, and dropping the client never
//! waits for the network. Only `ws://` is supported (no TLS).

use std::io::ErrorKind;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tungstenite::client::IntoClientRequest;
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Error, Message, WebSocket};

use crate::net_channels::MESSAGE_LIMIT;

/// Delay before a lost or refused connection is tried again.
pub const RETRY: Duration = Duration::from_secs(2);
/// Longest wait for the TCP connection, and for each step of the handshake and of a send.
const TIMEOUT: Duration = Duration::from_secs(3);
/// Delay between two pings.
const PING: Duration = Duration::from_secs(5);
/// A connection that received nothing for this long is dropped.
const SILENCE: Duration = Duration::from_secs(15);

/// State of the connection, shown on the node.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Status {
    pub connected: bool,
    /// Why there is no connection (kept until the next successful one).
    pub error: Option<String>,
}

/// Message waiting to be sent: its text and the minimum delay between two sendings.
#[derive(Default)]
struct Outbox {
    text: Option<Arc<str>>,
    interval: Duration,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    status: Mutex<Status>,
    outbox: Mutex<Outbox>,
}

pub struct WsClient {
    shared: Arc<Shared>,
    url: String,
    /// Last status read, kept when the thread holds the lock.
    status: Status,
}

impl WsClient {
    /// Starts the thread. `poll` is the read timeout: how late a submitted message or a stop
    /// request may be noticed.
    pub fn start(url: &str, poll: Duration, on_message: impl FnMut(&str) + Send + 'static) -> Result<Self, String> {
        check_url(url)?;
        let shared = Arc::new(Shared::default());
        let (thread_shared, thread_url) = (shared.clone(), url.to_string());
        std::thread::Builder::new()
            .name("projekt-websocket".into())
            .spawn(move || run(&thread_url, poll, &thread_shared, on_message))
            .map_err(|e| projekt_i18n::t!("websocket.error.connect", url = url, e = e))?;
        Ok(Self { shared, url: url.to_string(), status: Status::default() })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    /// Replaces the message to send (sent only if it differs from the last one sent).
    pub fn submit(&self, text: String, rate: f32) {
        if let Ok(mut outbox) = self.shared.outbox.try_lock() {
            outbox.interval = Duration::from_secs_f32(1.0 / rate.max(0.1));
            if outbox.text.as_deref() != Some(text.as_str()) {
                outbox.text = Some(text.into());
            }
        }
    }

    pub fn status(&mut self) -> Status {
        if let Ok(status) = self.shared.status.try_lock() {
            self.status = status.clone();
        }
        self.status.clone()
    }
}

impl Drop for WsClient {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

/// Refuses, before any network access, a URL that can never work.
pub fn check_url(url: &str) -> Result<(), String> {
    let invalid = || projekt_i18n::t!("websocket.error.url", url = url);
    let request = url.into_client_request().map_err(|_| invalid())?;
    match request.uri().scheme_str() {
        Some("ws") => request.uri().host().map(|_| ()).ok_or_else(invalid),
        Some("wss") => Err(projekt_i18n::t!("websocket.error.tls")),
        _ => Err(invalid()),
    }
}

fn open(url: &str) -> Result<WebSocket<TcpStream>, String> {
    let failed = |e: &dyn std::fmt::Display| projekt_i18n::t!("websocket.error.connect", url = url, e = e);
    let request = url.into_client_request().map_err(|e| failed(&e))?;
    let host = request.uri().host().unwrap_or_default().trim_matches(['[', ']']).to_string();
    let port = request.uri().port_u16().unwrap_or(80);
    let mut last = None;
    let mut stream = None;
    for address in (host.as_str(), port).to_socket_addrs().map_err(|e| failed(&e))? {
        match TcpStream::connect_timeout(&address, TIMEOUT) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last = Some(e),
        }
    }
    let Some(stream) = stream else {
        return Err(match last {
            Some(e) => failed(&e),
            None => failed(&projekt_i18n::t!("websocket.error.no_address")),
        });
    };
    stream.set_read_timeout(Some(TIMEOUT)).map_err(|e| failed(&e))?;
    stream.set_write_timeout(Some(TIMEOUT)).map_err(|e| failed(&e))?;
    let _ = stream.set_nodelay(true);
    let config = WebSocketConfig::default().max_message_size(Some(MESSAGE_LIMIT)).max_frame_size(Some(MESSAGE_LIMIT));
    let (socket, _) = tungstenite::client::client_with_config(request, stream, Some(config)).map_err(|e| failed(&e))?;
    Ok(socket)
}

/// Serves an open connection until it fails (`Err`) or the client is dropped (`Ok`).
fn serve(
    socket: &mut WebSocket<TcpStream>,
    poll: Duration,
    shared: &Shared,
    on_message: &mut impl FnMut(&str),
) -> Result<(), String> {
    socket.get_ref().set_read_timeout(Some(poll)).map_err(|e| e.to_string())?;
    let mut sent: Option<Arc<str>> = None;
    let mut sent_at = Instant::now();
    let mut heard = Instant::now();
    let mut pinged = Instant::now();
    while !shared.stop.load(Ordering::Relaxed) {
        let pending = shared.outbox.lock().ok().and_then(|o| {
            let text = o.text.clone()?;
            let due = sent.is_none() || sent_at.elapsed() >= o.interval;
            (due && sent.as_ref() != Some(&text)).then_some(text)
        });
        if let Some(text) = pending {
            socket.send(Message::text(&*text)).map_err(|e| e.to_string())?;
            sent = Some(text);
            sent_at = Instant::now();
        }
        if pinged.elapsed() >= PING {
            socket.send(Message::Ping(Default::default())).map_err(|e| e.to_string())?;
            pinged = Instant::now();
        }
        match socket.read() {
            Ok(message) => {
                heard = Instant::now();
                match message {
                    Message::Text(text) => on_message(text.as_str()),
                    Message::Binary(bytes) => on_message(&String::from_utf8_lossy(&bytes)),
                    _ => {}
                }
            }
            Err(Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
            Err(Error::ConnectionClosed | Error::AlreadyClosed) => return Err(projekt_i18n::t!("websocket.error.closed")),
            Err(e) => return Err(e.to_string()),
        }
        if heard.elapsed() >= SILENCE {
            return Err(projekt_i18n::t!("websocket.error.silent"));
        }
    }
    Ok(())
}

fn run(url: &str, poll: Duration, shared: &Shared, mut on_message: impl FnMut(&str)) {
    let set = |status: Status| {
        if let Ok(mut s) = shared.status.lock() {
            *s = status;
        }
    };
    while !shared.stop.load(Ordering::Relaxed) {
        match open(url) {
            Ok(mut socket) => {
                if shared.stop.load(Ordering::Relaxed) {
                    break;
                }
                set(Status { connected: true, error: None });
                match serve(&mut socket, poll, shared, &mut on_message) {
                    Ok(()) => {
                        let _ = socket.close(None);
                        let _ = socket.flush();
                    }
                    Err(e) => set(Status { connected: false, error: Some(projekt_i18n::t!("websocket.error.lost", url = url, e = e)) }),
                }
            }
            Err(e) => set(Status { connected: false, error: Some(e) }),
        }
        let failed_at = Instant::now();
        while failed_at.elapsed() < RETRY && !shared.stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::mpsc;

    const WAIT: Duration = Duration::from_secs(10);

    fn server() -> (TcpListener, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        (listener, url)
    }

    fn accept(listener: &TcpListener) -> WebSocket<TcpStream> {
        let (stream, _) = listener.accept().unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        tungstenite::accept(stream).unwrap()
    }

    fn next_text(socket: &mut WebSocket<TcpStream>) -> String {
        loop {
            if let Message::Text(text) = socket.read().expect("a message") {
                return text.as_str().to_string();
            }
        }
    }

    fn wait_until(mut ok: impl FnMut() -> bool) {
        let start = Instant::now();
        while !ok() {
            assert!(start.elapsed() < WAIT, "timed out");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn only_plain_websocket_urls_are_accepted() {
        assert!(check_url("ws://127.0.0.1:8080/path").is_ok());
        for url in ["", "127.0.0.1:8080", "http://localhost", "wss://example.org"] {
            assert!(check_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn receives_messages_and_reconnects_after_a_close() {
        let (listener, url) = server();
        let (tx, rx) = mpsc::channel();
        let mut client = WsClient::start(&url, Duration::from_millis(10), move |text| {
            let _ = tx.send(text.to_string());
        })
        .unwrap();
        let mut first = accept(&listener);
        first.send(Message::text("a=1")).unwrap();
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), "a=1");
        wait_until(|| client.status().connected);
        first.close(None).unwrap();
        first.flush().unwrap();
        drop(first);
        wait_until(|| client.status().error.is_some());
        let mut second = accept(&listener);
        second.send(Message::text("a=2")).unwrap();
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), "a=2");
        wait_until(|| client.status() == Status { connected: true, error: None });
    }

    #[test]
    fn sends_the_latest_message_at_a_bounded_rate() {
        let (listener, url) = server();
        let client = WsClient::start(&url, Duration::from_millis(5), |_| {}).unwrap();
        let mut socket = accept(&listener);
        client.submit("one".into(), 5.0);
        assert_eq!(next_text(&mut socket), "one");
        let sent = Instant::now();
        // Submitted faster than the rate: only the last one leaves, after the interval.
        for text in ["two", "three"] {
            std::thread::sleep(Duration::from_millis(20));
            client.submit(text.into(), 5.0);
        }
        assert_eq!(next_text(&mut socket), "three");
        assert!(sent.elapsed() >= Duration::from_millis(150), "{:?}", sent.elapsed());
    }

    #[test]
    fn a_refused_connection_gives_a_readable_error() {
        let (listener, url) = server();
        drop(listener);
        let mut client = WsClient::start(&url, Duration::from_millis(10), |_| {}).unwrap();
        wait_until(|| client.status().error.is_some());
        assert!(client.status().error.unwrap().contains(&url));
    }
}
