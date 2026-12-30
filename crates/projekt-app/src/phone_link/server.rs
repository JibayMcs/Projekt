//! The web server the phone talks to. It exists only as long as its [`PhoneServer`].
//!
//! One address, made of a random token, answers to `GET` (the page) and `POST` (the video).
//! Everything else is a 404 and no file of the disk is ever read. The token is good for one
//! video, for a limited time and a limited number of attempts. The video is written as it comes
//! through a fixed buffer (see [`super::storage`]); the name given by the phone is not even sent.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use projekt_i18n::t;

use super::http::{self, BodySize, Head};
use super::page::{self, Language};
use super::storage::{self, NewVideo, ReceivedVideo};

/// Ports of Projekt Link and of the MCP server of the user: never opened here.
const FORBIDDEN_PORTS: [u16; 2] = [47810, 47811];
/// Ports tried first: always the same, so that a firewall rule lasts.
const USUAL_PORTS: std::ops::Range<u16> = 47820..47830;
/// How late the server notices a connection.
const POLL: Duration = Duration::from_millis(20);
/// Connections served at the same time; the next ones are closed at once.
const MAX_CONNECTIONS: usize = 16;
/// Transfers one token allows, complete or not.
const MAX_ATTEMPTS: u32 = 20;
/// A transfer without news for this long gives way to a new one: the phone lost the network
/// and tries again.
const TAKE_OVER: Duration = Duration::from_secs(3);
const NOTIFY_EVERY: Duration = Duration::from_millis(100);
const BUFFER: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub struct Settings {
    /// Address listened to. All of them by default, so that the user can switch from one
    /// network to another without a new QR code for the page.
    pub listen: Ipv4Addr,
    /// `None`: the first free one of a small range, otherwise any.
    pub port: Option<u16>,
    pub max_bytes: u64,
    /// Time after which the address is refused.
    pub lifetime: Duration,
    /// Silence after which a transfer is considered cut.
    pub silence: Duration,
    pub folder: PathBuf,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            listen: Ipv4Addr::UNSPECIFIED,
            port: None,
            max_bytes: 4_000_000_000,
            lifetime: Duration::from_secs(60 * 60),
            silence: Duration::from_secs(20),
            folder: storage::standard_folder(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Interrupted,
    TooLarge { limit: u64 },
    DiskFull,
    Storage(String),
}

impl Failure {
    fn from_storage(e: &io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded | io::ErrorKind::FileTooLarge => Self::DiskFull,
            _ => Self::Storage(e.to_string()),
        }
    }

    /// Text for the window of Projekt.
    pub fn message(&self) -> String {
        match self {
            Self::Interrupted => t!("phone_link.error.interrupted"),
            Self::TooLarge { limit } => t!("phone_link.error.too_large", limit = page::gigabytes(*limit)),
            Self::DiskFull => t!("phone_link.error.disk_full"),
            Self::Storage(e) => t!("phone_link.error.storage", e = e),
        }
    }

    /// Status and text for the phone, in its language.
    fn reply(&self, language: Language) -> (u16, String) {
        match self {
            Self::Interrupted => (400, language.text("phone_link.error.interrupted", &[])),
            Self::TooLarge { limit } => (413, language.text("phone_link.error.too_large", &[("limit", page::gigabytes(*limit))])),
            Self::DiskFull => (507, language.text("phone_link.error.disk_full", &[])),
            Self::Storage(e) => (500, language.text("phone_link.error.storage", &[("e", e.clone())])),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Nobody opened the page yet.
    Waiting,
    PageOpened,
    Receiving { received: u64, total: u64 },
    /// Complete: see [`PhoneServer::take_video`]. The address no longer works.
    Received { bytes: u64 },
    /// The last transfer failed; the phone may try again.
    Failed(Failure),
    /// The address is too old or was used too many times: a new server is needed.
    Expired,
}

struct Transfer {
    id: u64,
    last_news: Instant,
}

struct State {
    status: Status,
    video: Option<ReceivedVideo>,
    transfer: Option<Transfer>,
    attempts: u32,
    next_id: u64,
    /// Open connections, to cut them when the server stops.
    sockets: HashMap<u64, TcpStream>,
}

struct Shared {
    token: String,
    settings: Settings,
    start: Instant,
    stop: AtomicBool,
    state: Mutex<State>,
    notify: Box<dyn Fn() + Send + Sync>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether the address can no longer receive a video.
    fn closed(&self, state: &State) -> bool {
        matches!(state.status, Status::Received { .. }) || self.start.elapsed() >= self.settings.lifetime || state.attempts >= MAX_ATTEMPTS
    }

    /// Records the news of a transfer. False if it was replaced or if the server stops.
    fn progress(&self, id: u64, received: u64, total: u64) -> bool {
        let mut state = self.state();
        match &mut state.transfer {
            Some(transfer) if transfer.id == id => transfer.last_news = Instant::now(),
            _ => return false,
        }
        state.status = Status::Receiving { received, total };
        !self.stop.load(Ordering::Relaxed)
    }

    /// Ends a transfer, unless another one replaced it.
    fn end(&self, id: u64, result: Result<ReceivedVideo, Failure>) -> bool {
        let mut state = self.state();
        if state.transfer.as_ref().map(|t| t.id) != Some(id) {
            return false;
        }
        state.transfer = None;
        match result {
            Ok(video) => {
                state.status = Status::Received { bytes: video.bytes() };
                state.video = Some(video);
            }
            Err(failure) => state.status = Status::Failed(failure),
        }
        drop(state);
        (self.notify)();
        true
    }
}

/// The running server. Dropping it closes the port, cuts the connections and deletes a video
/// nobody took.
pub struct PhoneServer {
    shared: Arc<Shared>,
    local: SocketAddr,
    thread: Option<JoinHandle<()>>,
}

impl PhoneServer {
    /// Opens the server. `notify` is called from its threads when the status changes (to repaint
    /// a window): it must neither block nor drop the server.
    pub fn start(settings: Settings, notify: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        let failed = |e: io::Error| t!("phone_link.error.bind", e = e);
        let listener = bind(settings.listen, settings.port)?;
        let local = listener.local_addr().map_err(failed)?;
        // Accepted by polling: the only way to stop that works everywhere, whatever the address.
        listener.set_nonblocking(true).map_err(failed)?;
        storage::remove_leftovers(&settings.folder);
        let shared = Arc::new(Shared {
            token: super::random_name::<16>()?,
            settings,
            start: Instant::now(),
            stop: AtomicBool::new(false),
            state: Mutex::new(State {
                status: Status::Waiting,
                video: None,
                transfer: None,
                attempts: 0,
                next_id: 0,
                sockets: HashMap::new(),
            }),
            notify: Box::new(notify),
        });
        let thread_shared = shared.clone();
        let thread = std::thread::Builder::new()
            .name("projekt-phone-link".into())
            .spawn(move || accept(&listener, &thread_shared))
            .map_err(failed)?;
        Ok(Self { shared, local, thread: Some(thread) })
    }

    pub fn port(&self) -> u16 {
        self.local.port()
    }

    /// Address of the page for a phone that reaches this machine through `ip` (see
    /// [`super::addresses::list`]). It holds the secret token: for the QR code only, not for a log.
    pub fn url(&self, ip: Ipv4Addr) -> String {
        format!("http://{ip}:{}/{}", self.port(), self.shared.token)
    }

    pub fn status(&self) -> Status {
        let state = self.shared.state();
        match state.status {
            Status::Received { .. } | Status::Receiving { .. } => state.status.clone(),
            _ if self.shared.closed(&state) => Status::Expired,
            _ => state.status.clone(),
        }
    }

    /// The complete video, once. Its file is deleted when the returned guard is dropped.
    pub fn take_video(&self) -> Option<ReceivedVideo> {
        self.shared.state().video.take()
    }
}

impl Drop for PhoneServer {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        for socket in self.shared.state().sockets.values() {
            let _ = socket.shutdown(Shutdown::Both);
        }
        // Short: every read and write of the connections has just been cut.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn bind(ip: Ipv4Addr, port: Option<u16>) -> Result<TcpListener, String> {
    let failed = |e: io::Error| t!("phone_link.error.bind", e = e);
    if let Some(port) = port {
        if FORBIDDEN_PORTS.contains(&port) {
            return Err(t!("phone_link.error.forbidden_port", port = port));
        }
        if port != 0 {
            return TcpListener::bind((ip, port)).map_err(failed);
        }
    } else if let Some(listener) = USUAL_PORTS.into_iter().find_map(|p| TcpListener::bind((ip, p)).ok()) {
        return Ok(listener);
    }
    // The system may give a forbidden port: it is held while another one is asked for.
    let mut refused = Vec::new();
    loop {
        let listener = TcpListener::bind((ip, 0)).map_err(failed)?;
        if !FORBIDDEN_PORTS.contains(&listener.local_addr().map_err(failed)?.port()) {
            return Ok(listener);
        }
        refused.push(listener);
    }
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    let mut threads: Vec<JoinHandle<()>> = Vec::new();
    while !shared.stop.load(Ordering::Relaxed) {
        let Ok((stream, _)) = listener.accept() else {
            std::thread::sleep(POLL);
            continue;
        };
        threads.retain(|t| !t.is_finished());
        // Windows hands down the mode of the listener.
        if threads.len() >= MAX_CONNECTIONS || stream.set_nonblocking(false).is_err() {
            continue;
        }
        let Ok(copy) = stream.try_clone() else { continue };
        let id = {
            let mut state = shared.state();
            // Under the lock: a server being stopped cuts what is registered, or nothing is.
            if shared.stop.load(Ordering::Relaxed) {
                break;
            }
            let id = state.next_id;
            state.next_id += 1;
            state.sockets.insert(id, copy);
            id
        };
        let connection = shared.clone();
        let spawned = std::thread::Builder::new().name("projekt-phone-link-client".into()).spawn(move || {
            if let Err(e) = serve(stream, id, &connection) {
                log::debug!("phone link: connection ended: {e}");
            }
            connection.state().sockets.remove(&id);
        });
        match spawned {
            Ok(thread) => threads.push(thread),
            Err(_) => {
                shared.state().sockets.remove(&id);
            }
        }
    }
    for thread in threads {
        let _ = thread.join();
    }
}

/// Comparison whose duration does not tell how much of the token is right.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |all, (x, y)| all | (x ^ y)) == 0
}

fn serve(mut stream: TcpStream, id: u64, shared: &Shared) -> io::Result<()> {
    let Some(head) = http::read_head(&mut stream)? else {
        return http::respond(&stream, 400, "text/plain", &Language::accepted(None).text("phone_link.reply.bad_request", &[]));
    };
    let language = Language::accepted(head.header("Accept-Language"));
    let decline = |status: u16, key: &str| http::respond(&stream, status, "text/plain", &language.text(key, &[]));
    if !same(head.path.trim_start_matches('/'), &shared.token) {
        return decline(404, "phone_link.reply.not_found");
    }
    match head.method.as_str() {
        "GET" => {
            {
                let mut state = shared.state();
                if shared.closed(&state) {
                    drop(state);
                    return decline(410, "phone_link.reply.closed");
                }
                if state.status == Status::Waiting {
                    state.status = Status::PageOpened;
                }
            }
            (shared.notify)();
            http::respond(&stream, 200, "text/html", &page::html(language, shared.settings.max_bytes))
        }
        "POST" => {
            let (status, text) = receive(&mut stream, id, &head, language, shared)?;
            http::respond(&stream, status, "text/plain", &text)
        }
        _ => decline(405, "phone_link.reply.bad_request"),
    }
}

/// Receives a video. An error means that the phone cannot be answered.
fn receive(stream: &mut TcpStream, id: u64, head: &Head, language: Language, shared: &Shared) -> io::Result<(u16, String)> {
    let reply = |status: u16, key: &str| Ok((status, language.text(key, &[])));
    let total = match head.body_size() {
        BodySize::Known(0) => return reply(400, "phone_link.reply.empty"),
        BodySize::Known(n) => n,
        BodySize::Unknown => return reply(411, "phone_link.reply.bad_request"),
        BodySize::Invalid => return reply(400, "phone_link.reply.bad_request"),
    };
    {
        let mut state = shared.state();
        if shared.closed(&state) {
            return reply(410, "phone_link.reply.closed");
        }
        if let Some(current) = &state.transfer {
            if current.last_news.elapsed() < TAKE_OVER {
                return reply(409, "phone_link.reply.busy");
            }
            if let Some(socket) = state.sockets.get(&current.id) {
                let _ = socket.shutdown(Shutdown::Both);
            }
        }
        state.attempts += 1;
        state.transfer = Some(Transfer { id, last_news: Instant::now() });
        state.status = Status::Receiving { received: 0, total };
    }
    (shared.notify)();
    let result = store(stream, id, head, total, shared);
    let (status, text) = match &result {
        Ok(_) => (200, language.text("phone_link.reply.received", &[])),
        Err(failure) => failure.reply(language),
    };
    let cut = matches!(result, Err(Failure::Interrupted));
    if !shared.end(id, result) || cut {
        return Err(io::ErrorKind::ConnectionAborted.into());
    }
    Ok((status, text))
}

fn store(stream: &mut TcpStream, id: u64, head: &Head, total: u64, shared: &Shared) -> Result<ReceivedVideo, Failure> {
    let limit = shared.settings.max_bytes;
    if total > limit {
        return Err(Failure::TooLarge { limit });
    }
    let mut video = NewVideo::create(&shared.settings.folder).map_err(|e| Failure::from_storage(&e))?;
    stream.set_read_timeout(Some(shared.settings.silence)).map_err(|_| Failure::Interrupted)?;
    if head.header("Expect").is_some_and(|v| v.eq_ignore_ascii_case("100-continue")) {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").map_err(|_| Failure::Interrupted)?;
    }
    let mut last_notice = Instant::now();
    copy(&mut head.body_start.as_slice().chain(stream), &mut video, total, |received| {
        let going_on = shared.progress(id, received, total);
        if last_notice.elapsed() >= NOTIFY_EVERY {
            last_notice = Instant::now();
            (shared.notify)();
        }
        going_on
    })?;
    video.finish(total).map_err(|e| Failure::from_storage(&e))
}

/// Copies exactly `total` bytes through a fixed buffer. `progress` returns false to give up.
fn copy(from: &mut impl Read, to: &mut impl Write, total: u64, mut progress: impl FnMut(u64) -> bool) -> Result<(), Failure> {
    let mut buffer = vec![0; BUFFER];
    let mut received = 0;
    while received < total {
        let wanted = usize::try_from(total - received).unwrap_or(BUFFER).min(BUFFER);
        let n = match from.read(&mut buffer[..wanted]) {
            Ok(0) => return Err(Failure::Interrupted),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Failure::Interrupted),
        };
        to.write_all(&buffer[..n]).map_err(|e| Failure::from_storage(&e))?;
        received += n as u64;
        if !progress(received) {
            return Err(Failure::Interrupted);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
