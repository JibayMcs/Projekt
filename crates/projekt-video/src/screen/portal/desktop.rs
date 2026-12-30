//! Client of `org.freedesktop.portal.ScreenCast` (xdg-desktop-portal) over D-Bus.
//!
//! zbus is used directly rather than through ashpd: `Screencast::start` of ashpd only returns
//! once the user has answered and hides the handle of the request, so an open dialog could not
//! be closed when the node goes away. zbus runs on its own executor thread (feature `async-io`,
//! no tokio runtime needed); the capture thread waits for the answers with [`drive`], which
//! gives up as soon as the capture stops.

use std::collections::HashMap;
use std::future::Future;
use std::os::fd::OwnedFd;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::Thread;
use std::time::{Duration, Instant};

use futures_core::Stream;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, MatchRule, MessageStream, message};

use super::{Ask, Hooks, OpenError};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SCREEN_CAST: &str = "org.freedesktop.portal.ScreenCast";
const REQUEST: &str = "org.freedesktop.portal.Request";
const SESSION: &str = "org.freedesktop.portal.Session";

/// Longest wait for an answer that does not depend on the user.
const ANSWER: Duration = Duration::from_secs(10);

/// Kinds of sources (`AvailableSourceTypes`).
pub const MONITOR: u32 = 1;
pub const WINDOW: u32 = 2;
/// Cursor modes (`AvailableCursorModes`).
const CURSOR_HIDDEN: u32 = 1;
const CURSOR_EMBEDDED: u32 = 2;
const CURSOR_METADATA: u32 = 4;
/// `persist_mode`: until the user revokes the permission.
const PERSIST: u32 = 2;

type Options<'a> = HashMap<&'a str, Value<'a>>;
type Results = HashMap<String, OwnedValue>;

/// Why [`drive`] gave up.
enum Halt {
    Cancelled,
    Timeout,
}

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

/// Runs `future` on this thread until it ends, `limit` passes or `cancelled` tells to stop.
fn drive<F: Future>(future: F, limit: Option<Duration>, cancelled: &dyn Fn() -> bool) -> Result<F::Output, Halt> {
    let mut future = pin!(future);
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let start = Instant::now();
    loop {
        if let Poll::Ready(out) = future.as_mut().poll(&mut context) {
            return Ok(out);
        }
        if cancelled() {
            return Err(Halt::Cancelled);
        }
        if limit.is_some_and(|l| start.elapsed() >= l) {
            return Err(Halt::Timeout);
        }
        std::thread::park_timeout(Duration::from_millis(20));
    }
}

/// Same, for an answer of D-Bus that does not depend on the user.
fn answer<T>(future: impl Future<Output = zbus::Result<T>>, cancelled: &dyn Fn() -> bool) -> Result<T, OpenError> {
    match drive(future, Some(ANSWER), cancelled) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(e)) => Err(OpenError::Unavailable(portal_error(&e))),
        Err(Halt::Cancelled) => Err(OpenError::Cancelled),
        Err(Halt::Timeout) => Err(OpenError::Unavailable(projekt_i18n::t!("screen.error.portal_silent"))),
    }
}

/// Readable message for a D-Bus error.
fn portal_error(e: &zbus::Error) -> String {
    if let zbus::Error::MethodError(name, _, _) = e {
        let short = name.as_str().rsplit('.').next().unwrap_or_default();
        if matches!(short, "ServiceUnknown" | "NameHasNoOwner") {
            return projekt_i18n::t!("screen.error.portal_absent");
        }
        if matches!(short, "UnknownInterface" | "UnknownMethod" | "UnknownObject" | "UnknownProperty" | "InvalidArgs") {
            return projekt_i18n::t!("screen.error.portal_no_screencast", e = e);
        }
    }
    projekt_i18n::t!("screen.error.portal", e = e)
}

/// Token naming a request or a session, unique in the process.
fn handle_token() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    format!("projekt_{}_{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Signals `interface.member` of the portal, queued from now on.
async fn signals(connection: &Connection, interface: &'static str, member: &'static str) -> zbus::Result<MessageStream> {
    let rule = MatchRule::builder().msg_type(message::Type::Signal).interface(interface)?.member(member)?.build();
    MessageStream::for_match_rule(rule, connection, Some(64)).await
}

async fn next(stream: &mut MessageStream) -> Option<zbus::Result<message::Message>> {
    std::future::poll_fn(|cx| Pin::new(&mut *stream).poll_next(cx)).await
}

fn is_from(message: &message::Message, path: &OwnedObjectPath) -> bool {
    message.header().path().is_some_and(|p| p.as_str() == path.as_str())
}

/// An open session of the portal, closed when dropped (which also ends the sharing indicator of
/// the desktop).
pub struct PortalSession {
    connection: Connection,
    path: OwnedObjectPath,
    closed: MessageStream,
}

impl PortalSession {
    /// True once the desktop has ended the session (sharing stopped by the user, compositor or
    /// portal gone). Never waits.
    pub fn ended(&mut self) -> bool {
        let mut context = Context::from_waker(Waker::noop());
        loop {
            match Pin::new(&mut self.closed).poll_next(&mut context) {
                Poll::Pending => return false,
                Poll::Ready(Some(Ok(m))) if !is_from(&m, &self.path) => {}
                Poll::Ready(_) => return true,
            }
        }
    }
}

impl Drop for PortalSession {
    fn drop(&mut self) {
        close(&self.connection, &self.path, SESSION);
    }
}

/// Closes a session or a request (its dialog goes away), without insisting.
fn close(connection: &Connection, path: &OwnedObjectPath, interface: &str) {
    let call = connection.call_method(Some(DESTINATION), path, Some(interface), "Close", &());
    let _ = drive(call, Some(Duration::from_secs(1)), &|| false);
}

/// What the user granted: the PipeWire node, and the connection that gives access to it.
pub struct Grant {
    pub session: PortalSession,
    pub node: u32,
    pub remote: OwnedFd,
}

/// Asks the desktop for a screen or a window on the session bus.
pub fn ask(ask: &Ask, hooks: &Hooks<'_>) -> Result<Grant, OpenError> {
    let connection = answer(Connection::session(), hooks.cancelled)?;
    ask_on(&connection, ask, hooks)
}

fn ask_on(connection: &Connection, ask: &Ask, hooks: &Hooks<'_>) -> Result<Grant, OpenError> {
    let property = |name: &'static str| {
        let get = async move {
            let reply = connection.call_method(Some(DESTINATION), PATH, Some("org.freedesktop.DBus.Properties"), "Get", &(SCREEN_CAST, name)).await?;
            let value: OwnedValue = reply.body().deserialize()?;
            u32::try_from(value).map_err(zbus::Error::from)
        };
        answer(get, hooks.cancelled)
    };
    let version = property("version")?;
    let kinds = property("AvailableSourceTypes")?;
    let kinds = if kinds & ask.kinds != 0 { kinds & ask.kinds } else { kinds & (MONITOR | WINDOW) };
    if kinds == 0 {
        return Err(OpenError::Unavailable(projekt_i18n::t!("screen.error.portal_no_source")));
    }
    let modes = if version >= 2 { property("AvailableCursorModes")? } else { 0 };

    let mut responses = answer(signals(connection, REQUEST, "Response"), hooks.cancelled)?;
    let closed = answer(signals(connection, SESSION, "Closed"), hooks.cancelled)?;

    let options = Options::from([("handle_token", handle_token().into()), ("session_handle_token", handle_token().into())]);
    let created = request(connection, &mut responses, "CreateSession", &(options,), Some(ANSWER), hooks.cancelled)?;
    let path = created
        .get("session_handle")
        .and_then(|v| match &**v {
            Value::Str(s) => OwnedObjectPath::try_from(s.as_str()).ok(),
            Value::ObjectPath(p) => Some(p.to_owned().into()),
            _ => None,
        })
        .ok_or_else(unexpected)?;
    // From here on, every way out closes the session.
    let session = PortalSession { connection: connection.clone(), path, closed };

    let mut options = Options::from([("handle_token", handle_token().into()), ("types", kinds.into()), ("multiple", false.into())]);
    if let Some(mode) = cursor_mode(modes, ask.cursor) {
        options.insert("cursor_mode", mode.into());
    }
    if version >= 4 {
        options.insert("persist_mode", PERSIST.into());
        if let Some(token) = &ask.token {
            options.insert("restore_token", token.as_str().into());
        }
    }
    request(connection, &mut responses, "SelectSources", &(&session.path, options), Some(ANSWER), hooks.cancelled)?;

    // The only step that waits for the user: no time limit, but it ends with the capture.
    (hooks.asking)();
    let options = Options::from([("handle_token", handle_token().into())]);
    let started = request(connection, &mut responses, "Start", &(&session.path, "", options), None, hooks.cancelled)?;
    let token = started.get("restore_token").and_then(|v| <&str>::try_from(v).ok());
    (hooks.token)(token);
    let node = started.get("streams").and_then(|v| first_node(v)).ok_or_else(unexpected)?;

    let open = async {
        let body = (&session.path, Options::new());
        let reply = connection.call_method(Some(DESTINATION), PATH, Some(SCREEN_CAST), "OpenPipeWireRemote", &body).await?;
        Ok(OwnedFd::from(reply.body().deserialize::<zbus::zvariant::OwnedFd>()?))
    };
    let remote = answer(open, hooks.cancelled)?;
    Ok(Grant { session, node, remote })
}

fn unexpected() -> OpenError {
    OpenError::Ended(projekt_i18n::t!("screen.error.portal_answer"))
}

/// Cursor as metadata when possible: Projekt then draws it, and the setting of each node applies
/// at once. Otherwise the compositor draws it or not, for the whole session.
fn cursor_mode(available: u32, wanted: bool) -> Option<u32> {
    let order = if wanted { [CURSOR_METADATA, CURSOR_EMBEDDED, CURSOR_HIDDEN] } else { [CURSOR_METADATA, CURSOR_HIDDEN, CURSOR_EMBEDDED] };
    order.into_iter().find(|m| available & m != 0)
}

/// Node of the first stream of a `Start` answer (`a(ua{sv})`).
fn first_node(streams: &Value<'_>) -> Option<u32> {
    let Value::Array(list) = streams else { return None };
    let Some(Value::Structure(stream)) = list.first() else { return None };
    match stream.fields().first() {
        Some(Value::U32(node)) => Some(*node),
        _ => None,
    }
}

/// Calls a method answered by a `Response` signal and waits for it. When the capture stops
/// first, the request is closed, and its dialog with it.
fn request<B>(
    connection: &Connection,
    responses: &mut MessageStream,
    method: &str,
    body: &B,
    limit: Option<Duration>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Results, OpenError>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let call = async {
        let reply = connection.call_method(Some(DESTINATION), PATH, Some(SCREEN_CAST), method, body).await?;
        reply.body().deserialize::<OwnedObjectPath>()
    };
    // Not cancellable: without its handle, a dialog could not be closed. The portal gives the
    // handle at once, before any dialog.
    let handle = answer(call, &|| false)?;
    let response = async {
        // Subscribed before the call: an answer that came before the handle is in the queue.
        while let Some(message) = next(responses).await {
            let message = message?;
            if is_from(&message, &handle) {
                return message.body().deserialize::<(u32, Results)>();
            }
        }
        Err(zbus::Error::InputOutput(Arc::new(std::io::ErrorKind::ConnectionAborted.into())))
    };
    match drive(response, limit, cancelled) {
        Ok(Ok((0, results))) => Ok(results),
        Ok(Ok((1, _))) => Err(OpenError::Refused),
        Ok(Ok(_)) => Err(OpenError::Ended(projekt_i18n::t!("screen.error.portal_ended"))),
        Ok(Err(e)) => Err(OpenError::Ended(portal_error(&e))),
        Err(halt) => {
            close(connection, &handle, REQUEST);
            Err(match halt {
                Halt::Cancelled => OpenError::Cancelled,
                Halt::Timeout => OpenError::Unavailable(projekt_i18n::t!("screen.error.portal_silent")),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixStream;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;

    use super::*;

    /// What the fake portal does when it is asked to start.
    #[derive(Clone, Copy, PartialEq)]
    enum Reaction {
        Accept,
        Deny,
        Fail,
        /// The dialog stays open.
        Wait,
    }

    #[derive(Default)]
    struct Seen {
        starts: u32,
        restore_token: Option<String>,
        cursor_mode: Option<u32>,
        closed: Vec<String>,
    }

    struct FakePortal {
        reaction: Reaction,
        version: u32,
        seen: Arc<Mutex<Seen>>,
    }

    struct Closable(&'static str, Arc<Mutex<Seen>>);

    #[zbus::interface(name = "org.freedesktop.portal.Request")]
    impl Closable {
        fn close(&self) {
            self.1.lock().unwrap().closed.push(self.0.into());
        }
    }

    struct ClosableSession(Arc<Mutex<Seen>>);

    #[zbus::interface(name = "org.freedesktop.portal.Session")]
    impl ClosableSession {
        fn close(&self) {
            self.0.lock().unwrap().closed.push("session".into());
        }
    }

    const SESSION_PATH: &str = "/org/freedesktop/portal/desktop/session/fake/one";

    /// Sends the `Response` of a request, before its handle is even returned (the worst order).
    async fn respond(connection: &Connection, name: &'static str, code: u32, results: Options<'_>) -> OwnedObjectPath {
        let path = OwnedObjectPath::try_from(format!("/org/freedesktop/portal/desktop/request/fake/{name}")).unwrap();
        if code != u32::MAX {
            connection.emit_signal(None::<&str>, &path, REQUEST, "Response", &(code, results)).await.unwrap();
        }
        path
    }

    #[zbus::interface(name = "org.freedesktop.portal.ScreenCast")]
    impl FakePortal {
        #[zbus(property, name = "version")]
        fn version(&self) -> u32 {
            self.version
        }

        #[zbus(property)]
        fn available_source_types(&self) -> u32 {
            MONITOR | WINDOW
        }

        #[zbus(property)]
        fn available_cursor_modes(&self) -> u32 {
            CURSOR_HIDDEN | CURSOR_EMBEDDED
        }

        async fn create_session(&self, _options: HashMap<String, OwnedValue>, #[zbus(connection)] c: &Connection) -> OwnedObjectPath {
            respond(c, "create", 0, Options::from([("session_handle", SESSION_PATH.into())])).await
        }

        async fn select_sources(
            &self,
            _session: OwnedObjectPath,
            options: HashMap<String, OwnedValue>,
            #[zbus(connection)] c: &Connection,
        ) -> OwnedObjectPath {
            {
                let mut seen = self.seen.lock().unwrap();
                seen.restore_token = options.get("restore_token").and_then(|v| <&str>::try_from(v).ok()).map(str::to_string);
                seen.cursor_mode = options.get("cursor_mode").and_then(|v| u32::try_from(v).ok());
            }
            respond(c, "select", 0, Options::new()).await
        }

        async fn start(
            &self,
            _session: OwnedObjectPath,
            _parent: String,
            _options: HashMap<String, OwnedValue>,
            #[zbus(connection)] c: &Connection,
        ) -> OwnedObjectPath {
            self.seen.lock().unwrap().starts += 1;
            let streams = vec![(42u32, Options::from([("source_type", 1u32.into())]))];
            let results = Options::from([("streams", Value::from(streams)), ("restore_token", "next-token".into())]);
            match self.reaction {
                Reaction::Accept => respond(c, "start", 0, results).await,
                Reaction::Deny => respond(c, "start", 1, Options::new()).await,
                Reaction::Fail => respond(c, "start", 2, Options::new()).await,
                Reaction::Wait => respond(c, "start", u32::MAX, Options::new()).await,
            }
        }

        fn open_pipe_wire_remote(&self, _session: OwnedObjectPath, _options: HashMap<String, OwnedValue>) -> zbus::zvariant::OwnedFd {
            OwnedFd::from(std::fs::File::open("/dev/null").unwrap()).into()
        }
    }

    /// Fake portal and its client over a socket pair: no bus, no desktop.
    fn fake(reaction: Reaction, version: u32) -> (Connection, Connection, Arc<Mutex<Seen>>) {
        let (a, b) = UnixStream::pair().unwrap();
        let seen = Arc::new(Mutex::new(Seen::default()));
        let portal = FakePortal { reaction, version, seen: seen.clone() };
        let (request, session) = (Closable("request", seen.clone()), ClosableSession(seen.clone()));
        let server = async move {
            zbus::connection::Builder::async_io_unix_stream(a)
                .server(zbus::Guid::generate())?
                .p2p()
                .serve_at(PATH, portal)?
                .serve_at("/org/freedesktop/portal/desktop/request/fake/start", request)?
                .serve_at(SESSION_PATH, session)?
                .build()
                .await
        };
        // Both ends authenticate each other: the server needs its own thread.
        let server = std::thread::spawn(move || drive(server, Some(ANSWER), &|| false).ok().unwrap().unwrap());
        let client = drive(zbus::connection::Builder::async_io_unix_stream(b).p2p().build(), Some(ANSWER), &|| false).ok().unwrap().unwrap();
        (server.join().unwrap(), client, seen)
    }

    fn wanted(token: Option<&str>) -> Ask {
        Ask { kinds: MONITOR | WINDOW, token: token.map(str::to_string), cursor: true }
    }

    #[test]
    fn accepted_then_ended_by_the_desktop() {
        let (server, client, seen) = fake(Reaction::Accept, 5);
        let kept = Mutex::new(None);
        let asked = AtomicBool::new(false);
        let hooks = Hooks {
            cancelled: &|| false,
            asking: &|| asked.store(true, Ordering::Relaxed),
            token: &|t| *kept.lock().unwrap() = t.map(str::to_string),
        };
        let mut grant = ask_on(&client, &wanted(Some("old-token")), &hooks).expect("granted");
        assert_eq!(grant.node, 42);
        assert!(asked.load(Ordering::Relaxed));
        assert_eq!(kept.lock().unwrap().as_deref(), Some("next-token"));
        assert_eq!(seen.lock().unwrap().restore_token.as_deref(), Some("old-token"));
        assert_eq!(seen.lock().unwrap().cursor_mode, Some(CURSOR_EMBEDDED), "no metadata mode here");
        assert!(!grant.session.ended());
        // Another session ends, then ours.
        let end = |path: &'static str| {
            let details = Options::new();
            drive(server.emit_signal(None::<&str>, path, SESSION, "Closed", &(details,)), Some(ANSWER), &|| false).ok().unwrap().unwrap();
        };
        end("/org/freedesktop/portal/desktop/session/fake/other");
        std::thread::sleep(Duration::from_millis(50));
        assert!(!grant.session.ended());
        end(SESSION_PATH);
        let start = Instant::now();
        while !grant.session.ended() {
            assert!(start.elapsed() < Duration::from_secs(5), "end of the session not seen");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn refusal_and_failure_are_told_apart_and_close_the_session() {
        let hooks = Hooks { cancelled: &|| false, asking: &|| {}, token: &|_| panic!("no token without consent") };
        let (_server, client, seen) = fake(Reaction::Deny, 5);
        assert!(matches!(ask_on(&client, &wanted(None), &hooks), Err(OpenError::Refused)));
        assert_eq!(seen.lock().unwrap().starts, 1);
        assert_eq!(seen.lock().unwrap().closed, ["session"]);
        let (_server, client, _) = fake(Reaction::Fail, 5);
        assert!(matches!(ask_on(&client, &wanted(None), &hooks), Err(OpenError::Ended(_))));
    }

    #[test]
    fn stopping_the_capture_closes_the_dialog() {
        let (_server, client, seen) = fake(Reaction::Wait, 5);
        let asked = AtomicBool::new(false);
        let hooks = Hooks { cancelled: &|| asked.load(Ordering::Relaxed), asking: &|| asked.store(true, Ordering::Relaxed), token: &|_| {} };
        assert!(matches!(ask_on(&client, &wanted(None), &hooks), Err(OpenError::Cancelled)));
        assert_eq!(seen.lock().unwrap().closed, ["request", "session"]);
    }

    #[test]
    fn old_portals_get_no_token() {
        let (_server, client, seen) = fake(Reaction::Accept, 3);
        let hooks = Hooks { cancelled: &|| false, asking: &|| {}, token: &|_| {} };
        assert!(ask_on(&client, &wanted(Some("old-token")), &hooks).is_ok());
        assert_eq!(seen.lock().unwrap().restore_token, None);
    }

    #[test]
    fn a_bus_without_the_portal_gives_a_readable_error() {
        let (a, b) = UnixStream::pair().unwrap();
        let server = std::thread::spawn(move || {
            let build = async { zbus::connection::Builder::async_io_unix_stream(a).server(zbus::Guid::generate())?.p2p().serve_at("/other", ClosableSession(Default::default()))?.build().await };
            drive(build, Some(ANSWER), &|| false).ok().unwrap().unwrap()
        });
        let client = drive(zbus::connection::Builder::async_io_unix_stream(b).p2p().build(), Some(ANSWER), &|| false).ok().unwrap().unwrap();
        let _server = server.join().unwrap();
        let hooks = Hooks { cancelled: &|| false, asking: &|| panic!("nothing to ask"), token: &|_| {} };
        match ask_on(&client, &wanted(None), &hooks) {
            Err(OpenError::Unavailable(e)) => assert!(!e.is_empty()),
            _ => panic!("an error is expected"),
        }
    }

    #[test]
    fn cursor_modes() {
        assert_eq!(cursor_mode(7, true), Some(CURSOR_METADATA));
        assert_eq!(cursor_mode(3, true), Some(CURSOR_EMBEDDED));
        assert_eq!(cursor_mode(3, false), Some(CURSOR_HIDDEN));
        assert_eq!(cursor_mode(0, true), None);
    }
}
