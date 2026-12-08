//! `channels.http_in`: a small HTTP server that drives channels from a phone or a script.
//!
//! - `POST /channels`: a JSON object `{"name": value}` (or `name=value` text); answers with
//!   all the channels.
//! - `GET /channels`: all the channels as a JSON object.
//!
//! The server runs on its own threads; the render thread only reads the store with `try_lock`.
//! It listens on this machine only (127.0.0.1) unless `network` is set. A port that cannot be
//! opened is tried again every [`RETRY`].
//!
//! A web page of another site must not drive the show through the browser of the user: a
//! request with a foreign `Origin` is refused, and so is, in local mode, a `Host` that is not
//! this machine (DNS rebinding). There is no authentication.

use std::io::{Cursor, Read};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tiny_http::{Header, Method, Request, Response, Server};

use crate::net_channels::{MESSAGE_LIMIT, SharedStore, StoreReader};
use crate::{Context, OpResult, Operator, operator};

/// Ports used by Projekt Link and by the MCP server of the user: never opened by a node.
const FORBIDDEN_PORTS: [u16; 2] = [47810, 47811];
/// Delay before a port that could not be opened is tried again.
const RETRY: Duration = Duration::from_secs(2);
/// How late the server thread notices a stop request.
const POLL: Duration = Duration::from_millis(50);
/// Longest wait for the server thread when the node closes it, so the port can be reused.
const STOP_WAIT: Duration = Duration::from_millis(200);

fn header<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    request.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str())
}

/// Whether a request with these `Origin` and `Host` headers may be served.
fn allowed(origin: Option<&str>, host: Option<&str>, network: bool) -> bool {
    if let Some(origin) = origin
        && Some(origin) != host.map(|h| format!("http://{h}")).as_deref()
    {
        return false;
    }
    let Some(host) = host else { return true };
    // Name without the port (`[::1]:9100` keeps its brackets).
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    network || matches!(name, "127.0.0.1" | "localhost" | "[::1]")
}

fn reply(status: u16, body: String) -> Response<Cursor<Vec<u8>>> {
    let mut response = Response::from_string(body).with_status_code(status);
    if let Ok(h) = Header::from_bytes("Content-Type", "application/json; charset=utf-8") {
        response.add_header(h);
    }
    response
}

fn error(status: u16, message: String) -> Response<Cursor<Vec<u8>>> {
    reply(status, serde_json::json!({ "error": message }).to_string())
}

fn answer(request: &mut Request, store: &SharedStore, network: bool) -> Response<Cursor<Vec<u8>>> {
    if !allowed(header(request, "Origin"), header(request, "Host"), network) {
        return error(403, projekt_i18n::t!("node.channels.http_in.error.origin"));
    }
    if request.url().split('?').next() != Some("/channels") {
        return error(404, projekt_i18n::t!("node.channels.http_in.error.path"));
    }
    match request.method() {
        Method::Get => {}
        Method::Post => {
            let mut body = Vec::new();
            let oversized = request.body_length().is_some_and(|n| n > MESSAGE_LIMIT)
                || request.as_reader().take(MESSAGE_LIMIT as u64 + 1).read_to_end(&mut body).is_ok_and(|n| n > MESSAGE_LIMIT);
            if oversized {
                return error(413, projekt_i18n::t!("node.channels.http_in.error.too_large"));
            }
            let understood = std::str::from_utf8(&body).is_ok_and(|text| store.lock().is_ok_and(|mut s| s.receive(text)));
            if !understood {
                return error(400, projekt_i18n::t!("node.channels.http_in.error.body"));
            }
        }
        _ => return error(405, projekt_i18n::t!("node.channels.http_in.error.method")),
    }
    let json = store.lock().map(|s| s.json()).unwrap_or_else(|_| "{}".into());
    reply(200, json)
}

/// Server thread of a port.
pub struct HttpServer {
    /// Port requested and scope (every interface or this machine only).
    scope: (u16, bool),
    local: SocketAddr,
    server: Option<Arc<Server>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl HttpServer {
    /// Opens `port` (0: ephemeral, for tests) and serves the channels of `store`.
    pub fn start(port: u16, network: bool, store: SharedStore) -> Result<Self, String> {
        if FORBIDDEN_PORTS.contains(&port) {
            return Err(projekt_i18n::t!("node.channels.http_in.error.forbidden_port", port = port));
        }
        let failed = |e: &dyn std::fmt::Display| projekt_i18n::t!("node.channels.http_in.error.bind", port = port, e = e);
        let address = if network { "0.0.0.0" } else { "127.0.0.1" };
        let server = Arc::new(Server::http((address, port)).map_err(|e| failed(&e))?);
        let local = server.server_addr().to_ip().ok_or_else(|| failed(&"no IP address"))?;
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_server, thread_stop) = (server.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("projekt-http-in".into())
            .spawn(move || {
                while !thread_stop.load(Ordering::Relaxed) {
                    match thread_server.recv_timeout(POLL) {
                        Ok(Some(mut request)) => {
                            let response = answer(&mut request, &store, network);
                            let _ = request.respond(response);
                        }
                        Ok(None) => {}
                        Err(_) => std::thread::sleep(POLL),
                    }
                }
            })
            .map_err(|e| failed(&e))?;
        Ok(Self { scope: (port, network), local, server: Some(server), stop, thread: Some(thread) })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local
    }
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(server) = &self.server {
            server.unblock();
        }
        // Not an unbounded join: a client sending its body slowly must not freeze the caller.
        if let Some(thread) = self.thread.take() {
            let start = Instant::now();
            while !thread.is_finished() && start.elapsed() < STOP_WAIT {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        // The last reference closes the listening socket.
        self.server = None;
        // tiny_http wakes its accept thread by connecting to the bound address, which does not
        // work with 0.0.0.0 on Windows: a second wake-up through the loopback.
        if self.scope.1 {
            let _ = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], self.local.port())), STOP_WAIT);
        }
    }
}

#[derive(Default)]
struct HttpIn {
    server: Option<HttpServer>,
    /// Last failed opening: its scope, when it happened and the error.
    failure: Option<((u16, bool), Instant, String)>,
    store: SharedStore,
    reader: StoreReader,
}

impl Operator for HttpIn {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let raw = ctx.params.int("port");
        let Some(port) = u16::try_from(raw).ok().filter(|p| *p != 0) else {
            self.server = None;
            return Err(projekt_i18n::t!("node.channels.http_in.error.port", port = raw));
        };
        let scope = (port, ctx.params.bool("network"));
        if self.server.as_ref().map(|s| s.scope) != Some(scope) {
            self.server = None;
            if let Some((failed, at, message)) = &self.failure
                && *failed == scope
                && at.elapsed() < RETRY
            {
                return Err(message.clone());
            }
            // A new store: the values of another port are not carried over.
            self.store = SharedStore::default();
            self.reader = StoreReader::default();
            match HttpServer::start(scope.0, scope.1, self.store.clone()) {
                Ok(server) => {
                    self.failure = None;
                    self.server = Some(server);
                }
                Err(message) => {
                    self.failure = Some((scope, Instant::now(), message.clone()));
                    return Err(message);
                }
            }
        }
        Ok(match self.reader.changes(&self.store) {
            Some(channels) => OpResult::Channels(channels),
            None => OpResult::Unchanged,
        })
    }

    fn info(&self) -> Option<String> {
        let server = self.server.as_ref()?;
        let port = server.local_addr().port();
        let mut info = if server.scope.1 {
            projekt_i18n::t!("node.channels.http_in.info.network", port = port)
        } else {
            projekt_i18n::t!("node.channels.http_in.info.local", port = port)
        };
        if self.reader.unreadable() > 0 {
            info = format!("{info}\n{}", projekt_i18n::t!("node.channels.http_in.info.unreadable", count = self.reader.unreadable()));
        }
        Some(info)
    }
}

operator!("channels.http_in", HttpIn);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History};
    use std::io::Write;
    use std::net::TcpListener;

    /// Sends a raw request and returns the status code and the body.
    fn exchange(address: SocketAddr, request_line: &str, headers: &str, body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(address).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let host = if headers.contains("Host:") { String::new() } else { format!("Host: {address}\r\n") };
        write!(
            stream,
            "{request_line} HTTP/1.1\r\n{host}{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        let status = answer.split_whitespace().nth(1).unwrap().parse().unwrap();
        let body = answer.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
        (status, body)
    }

    #[test]
    fn channels_are_posted_and_read_back() {
        let server = HttpServer::start(0, false, SharedStore::default()).unwrap();
        let at = server.local_addr();
        assert!(at.ip().is_loopback());
        assert_eq!(exchange(at, "GET /channels", "", ""), (200, "{}".into()));
        let posted = exchange(at, "POST /channels", "Content-Type: application/json\r\n", r#"{"x": 0.5, "go": true}"#);
        assert_eq!(posted, (200, r#"{"go":1.0,"x":0.5}"#.into()));
        assert_eq!(exchange(at, "POST /channels", "", "x=2").0, 200);
        assert_eq!(exchange(at, "GET /channels?t=1", "", ""), (200, r#"{"go":1.0,"x":2.0}"#.into()));
        assert_eq!(exchange(at, "POST /channels", "", "{broken").0, 400);
        assert_eq!(exchange(at, "POST /channels", "", &"a".repeat(MESSAGE_LIMIT + 1)).0, 413);
        assert_eq!(exchange(at, "GET /other", "", "").0, 404);
        assert_eq!(exchange(at, "DELETE /channels", "", "").0, 405);
    }

    #[test]
    fn web_pages_of_other_sites_are_refused() {
        let server = HttpServer::start(0, false, SharedStore::default()).unwrap();
        let at = server.local_addr();
        assert_eq!(exchange(at, "POST /channels", "Origin: http://example.org\r\n", "x=1").0, 403);
        assert_eq!(exchange(at, "GET /channels", "Host: example.org\r\n", "").0, 403);
        assert_eq!(exchange(at, "GET /channels", "", ""), (200, "{}".into()));
        assert!(allowed(Some("http://192.168.1.2:9100"), Some("192.168.1.2:9100"), true));
        assert!(!allowed(Some("null"), Some("192.168.1.2:9100"), true));
        assert!(allowed(None, Some("localhost"), false));
        assert!(allowed(None, Some("[::1]:9100"), false));
        assert!(!allowed(None, Some("192.168.1.2:9100"), false));
    }

    #[test]
    fn forbidden_ports_are_refused() {
        for port in FORBIDDEN_PORTS {
            assert!(HttpServer::start(port, false, SharedStore::default()).is_err());
        }
    }

    #[test]
    fn the_node_publishes_what_is_posted() {
        let Some(mut e) = engine() else { return };
        // A free port: given by the system, then released for the node.
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.http_in");
        int(&mut g, n, "port", i32::from(port));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let at = SocketAddr::from(([127, 0, 0, 1], port));
        assert_eq!(exchange(at, "POST /channels", "", r#"{"level": 0.25}"#).0, 200);
        e.evaluate(g.graph(), 0.1, &[n]).unwrap();
        assert_eq!(e.channels(n), vec![("level".to_string(), 0.25)]);
    }

    #[test]
    fn a_busy_port_is_an_error_on_the_node() {
        let Some(mut e) = engine() else { return };
        let busy = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.http_in");
        int(&mut g, n, "port", i32::from(busy.local_addr().unwrap().port()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
