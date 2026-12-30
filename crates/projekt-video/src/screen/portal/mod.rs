//! Capture through the desktop: xdg-desktop-portal (ScreenCast) for the choice and the consent,
//! PipeWire for the images. It is the only way to see a Wayland session, and GNOME offers it
//! under X11 too (source `portal`).
//!
//! Rules kept here, whatever the compositor:
//! - the dialog of the desktop opens once per activation of a node. A refusal, or sharing stopped
//!   from the desktop, is final for that source until the user turns the node off and on again
//!   ([`Desk::allow_again`]), even if the node is rebuilt meanwhile;
//! - one dialog at a time, and nodes with the same source share one session;
//! - everything runs on the capture thread, the executor of zbus and the thread of PipeWire: the
//!   interface and the render only take the last frame.

mod desktop;
mod pipewire;
mod pod;
mod tokens;

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError, Weak};
use std::time::{Duration, Instant};

use super::{CaptureStatus, GrabError, ScreenFrame, Shared, SourceKind, SourceRequest, blend_cursor, crop, pause, set_status};
use tokens::TokenStore;

/// Source captured through the desktop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// `portal`, `portal: <label>`, or the text of `source` in a Wayland session. Each key has
    /// its own choice and its own token.
    key: String,
    kinds: u32,
}

/// Source of an explicit `portal` or `portal: <label>`.
pub fn explicit(wanted: &str) -> Option<Source> {
    let (prefix, label) = wanted.split_once(':').unwrap_or((wanted, ""));
    if !prefix.trim().eq_ignore_ascii_case("portal") {
        return None;
    }
    let label = label.trim();
    let key = if label.is_empty() { "portal".into() } else { format!("portal: {label}") };
    Some(Source { key, kinds: desktop::MONITOR | desktop::WINDOW })
}

/// Source that a Wayland session can only give through the desktop: nothing named, or a screen
/// (X11 would only show the XWayland content). The name of a screen cannot be passed on to the
/// dialog, it only tells the choices apart.
pub fn of_wayland(wanted: &str) -> Option<Source> {
    let request = SourceRequest::parse(wanted);
    match request.kind {
        Some(SourceKind::Window) => None,
        _ if request.name.is_empty() => explicit("portal"),
        Some(SourceKind::Screen) => Some(screen(&request.name)),
        None => None,
    }
}

/// The screen `name`, to be chosen in the dialog.
pub fn screen(name: &str) -> Source {
    Source { key: format!("screen: {name}"), kinds: desktop::MONITOR }
}

/// What is asked to the desktop.
struct Ask {
    kinds: u32,
    /// Restore token of a previous choice.
    token: Option<String>,
    /// Cursor drawn by the compositor when it cannot be sent apart.
    cursor: bool,
}

/// Calls made while a source is opened.
struct Hooks<'a> {
    /// True once the capture is no longer wanted.
    cancelled: &'a dyn Fn() -> bool,
    /// The dialog is about to open.
    asking: &'a dyn Fn(),
    /// The user agreed: restore token for the next time.
    token: &'a dyn Fn(Option<&str>),
}

#[derive(Debug, PartialEq)]
enum OpenError {
    /// The capture was stopped meanwhile.
    Cancelled,
    /// The user said no.
    Refused,
    /// The desktop cannot do it; nothing was asked to the user.
    Unavailable(String),
    /// It failed once the user had been asked.
    Ended(String),
}

struct Image {
    width: u32,
    height: u32,
    /// BGRA, rows packed, alpha 255, without the cursor (unless the compositor drew it).
    data: Vec<u8>,
}

struct CursorImage {
    width: u32,
    height: u32,
    /// ARGB words, premultiplied.
    argb: Vec<u32>,
}

/// Last image and cursor; the serials change with them.
#[derive(Clone, Default)]
struct Picture {
    image: Option<Arc<Image>>,
    image_serial: u64,
    cursor: Option<Arc<CursorImage>>,
    cursor_at: (i32, i32),
    cursor_serial: u64,
}

/// Flow of images of an accepted source.
trait Feed: Send {
    /// Updates `picture` with what came since the last call, without waiting for more. An error
    /// is final: the flow is cut.
    fn poll(&mut self, picture: &mut Picture) -> Result<(), String>;
}

trait Backend: Send + Sync {
    fn open(&self, ask: &Ask, hooks: &Hooks<'_>) -> Result<Box<dyn Feed>, OpenError>;
}

/// The real desktop.
struct System;

struct SystemFeed {
    // Dropped first: the images stop before the session is closed.
    images: pipewire::PipeWireFeed,
    session: desktop::PortalSession,
}

impl Feed for SystemFeed {
    fn poll(&mut self, picture: &mut Picture) -> Result<(), String> {
        if self.session.ended() {
            return Err(projekt_i18n::t!("screen.error.portal_closed"));
        }
        self.images.poll(picture)
    }
}

impl Backend for System {
    fn open(&self, ask: &Ask, hooks: &Hooks<'_>) -> Result<Box<dyn Feed>, OpenError> {
        // The library first: no question to the user for images that could not be read.
        let library = pipewire::library().map_err(OpenError::Unavailable)?;
        let grant = desktop::ask(ask, hooks)?;
        let images = pipewire::PipeWireFeed::connect(library, grant.remote, grant.node).map_err(OpenError::Ended)?;
        Ok(Box::new(SystemFeed { images, session: grant.session }))
    }
}

struct Flow {
    feed: Box<dyn Feed>,
    picture: Picture,
    cut: Option<String>,
}

/// An accepted source, shared by the captures of the same key.
struct Session(Mutex<Flow>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Openings of the process: the dialog, the live sessions and the refusals.
struct Desk {
    backend: Box<dyn Backend>,
    tokens: TokenStore,
    /// Held while the desktop is asked: one dialog at a time.
    dialog: Mutex<()>,
    live: Mutex<HashMap<String, Weak<Session>>>,
    /// Sources not to be asked again, with the message to show.
    halted: Mutex<HashMap<String, String>>,
}

impl Desk {
    fn new(backend: Box<dyn Backend>, tokens: TokenStore) -> Self {
        Self { backend, tokens, dialog: Mutex::default(), live: Mutex::default(), halted: Mutex::default() }
    }

    fn halt(&self, key: &str, message: &str) {
        lock(&self.halted).insert(key.to_string(), message.to_string());
    }

    /// The user acted on the node: its source may be asked again.
    fn allow_again(&self, key: &str) {
        lock(&self.halted).remove(key);
    }

    /// Answer known without asking: a refusal, or a session already open.
    fn known(&self, key: &str) -> Option<Result<Arc<Session>, String>> {
        if let Some(message) = lock(&self.halted).get(key) {
            return Some(Err(message.clone()));
        }
        let session = lock(&self.live).get(key).and_then(Weak::upgrade)?;
        let open = lock(&session.0).cut.is_none();
        open.then_some(Ok(session))
    }

    /// Session of `source`, asked to the desktop if needed. `None`: cancelled.
    fn acquire(&self, source: &Source, cursor: bool, cancelled: &dyn Fn() -> bool, asking: &dyn Fn()) -> Option<Result<Arc<Session>, String>> {
        let _dialog = loop {
            if cancelled() {
                return None;
            }
            if let Some(known) = self.known(&source.key) {
                return Some(known);
            }
            match self.dialog.try_lock() {
                Ok(guard) => break guard,
                Err(TryLockError::Poisoned(e)) => break e.into_inner(),
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        // Answered by another node just before the lock.
        if let Some(known) = self.known(&source.key) {
            return Some(known);
        }
        let ask = Ask { kinds: source.kinds, token: self.tokens.get(&source.key), cursor };
        let hooks = Hooks { cancelled, asking, token: &|t| self.tokens.set(&source.key, t) };
        match self.backend.open(&ask, &hooks) {
            Ok(feed) => {
                let session = Arc::new(Session(Mutex::new(Flow { feed, picture: Picture::default(), cut: None })));
                lock(&self.live).insert(source.key.clone(), Arc::downgrade(&session));
                Some(Ok(session))
            }
            Err(OpenError::Cancelled) => None,
            Err(OpenError::Unavailable(e)) => Some(Err(e)),
            Err(OpenError::Refused) => {
                let message = projekt_i18n::t!("screen.error.portal_refused");
                self.tokens.set(&source.key, None);
                self.halt(&source.key, &message);
                Some(Err(message))
            }
            Err(OpenError::Ended(e)) => {
                self.halt(&source.key, &e);
                Some(Err(e))
            }
        }
    }

    /// Last picture of a session; the first capture to see the flow cut halts the source.
    fn picture(&self, key: &str, session: &Session) -> Result<Picture, String> {
        let flow = &mut *lock(&session.0);
        if let Some(e) = &flow.cut {
            return Err(e.clone());
        }
        if let Err(e) = flow.feed.poll(&mut flow.picture) {
            self.halt(key, &e);
            flow.cut = Some(e.clone());
            return Err(e);
        }
        Ok(flow.picture.clone())
    }
}

fn desk() -> &'static Desk {
    static DESK: OnceLock<Desk> = OnceLock::new();
    DESK.get_or_init(|| Desk::new(Box::new(System), TokenStore::of_user()))
}

/// The user turned off, or changed, a node whose source was `wanted`: the desktop may be asked
/// again for it.
pub fn allow_again(wanted: &str) {
    if let Some(source) = explicit(wanted).or_else(|| of_wayland(wanted)) {
        desk().allow_again(&source.key);
    } else if !wanted.trim().is_empty() {
        // An XWayland screen named without its prefix (see `screen`).
        desk().allow_again(&screen(wanted.trim()).key);
    }
}

/// Body of the capture thread for a source of the desktop. Returns when the capture stops or
/// when the source is refused or cut: nothing is retried by itself.
pub fn capture(shared: &Shared, source: &Source) {
    // While a label is being typed, each letter is another source: no dialog for those.
    if pause(shared, Duration::from_millis(500)) {
        capture_from(desk(), shared, source);
    }
}

fn capture_from(desk: &Desk, shared: &Shared, source: &Source) {
    let options = || shared.options.lock().map(|o| *o).unwrap_or_default();
    let stopped = || shared.stop.load(Ordering::Relaxed);
    let asking = || set_status(shared, CaptureStatus::AwaitingUser);
    let session = match desk.acquire(source, options().cursor, &stopped, &asking) {
        None => return,
        Some(Ok(s)) => s,
        Some(Err(e)) => return set_status(shared, CaptureStatus::Failed(e)),
    };
    set_status(shared, CaptureStatus::Opening);
    let (mut window, mut count) = (Instant::now(), 0u32);
    let mut last_drawn = None;
    let mut last_size = None;
    while !stopped() {
        let options = options();
        let started = Instant::now();
        let picture = match desk.picture(&source.key, &session) {
            Ok(p) => p,
            Err(e) => {
                shared.fps.store(0, Ordering::Relaxed);
                return set_status(shared, CaptureStatus::Failed(e));
            }
        };
        let elapsed = window.elapsed();
        if elapsed >= Duration::from_secs(1) {
            shared.fps.store((count as f32 / elapsed.as_secs_f32()).to_bits(), Ordering::Relaxed);
            (window, count) = (Instant::now(), 0);
        }
        // Compositors send an image when something changes: a still screen costs nothing.
        let cursor = picture.cursor.as_ref().filter(|_| options.cursor);
        let drawn = (picture.image_serial, options.cursor.then_some(picture.cursor_serial), options.region);
        let Some(image) = picture.image.as_ref().filter(|_| last_drawn != Some(drawn)) else {
            if !pause(shared, Duration::from_millis(5)) {
                return;
            }
            continue;
        };
        last_drawn = Some(drawn);
        match crop(&image.data, image.width, image.height, &options.region) {
            Ok((width, height, mut data)) => {
                if let Some(c) = cursor {
                    let at = (picture.cursor_at.0 - options.region.x as i32, picture.cursor_at.1 - options.region.y as i32);
                    blend_cursor(&mut data, (width, height), at, (c.width, c.height), &c.argb);
                }
                let sequence = shared.sequence.load(Ordering::Relaxed) + 1;
                if let Ok(mut l) = shared.latest.lock() {
                    *l = Some(Arc::new(ScreenFrame { width, height, data, sequence }));
                }
                shared.sequence.store(sequence, Ordering::Relaxed);
                count += 1;
                if last_size != Some((width, height)) {
                    last_size = Some((width, height));
                    set_status(shared, CaptureStatus::Running { source: source.key.clone(), width, height });
                }
            }
            // Region outside the source: shown until the region or the size changes.
            Err(GrabError::Lost(e) | GrabError::Failed(e)) => {
                last_size = None;
                set_status(shared, CaptureStatus::Failed(e));
            }
        }
        let period = Duration::from_secs_f32(1.0 / options.max_fps.clamp(1.0, 240.0));
        if let Some(rest) = period.checked_sub(started.elapsed())
            && !pause(shared, rest)
        {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicU32};

    use super::super::{CaptureOptions, Region};
    use super::*;

    #[derive(Clone, Default)]
    struct Script {
        /// Answers to the openings, in order; accepted afterwards.
        answers: Arc<Mutex<Vec<OpenError>>>,
        openings: Arc<AtomicU32>,
        tokens_seen: Arc<Mutex<Vec<Option<String>>>>,
        /// Side of the images sent.
        side: Arc<AtomicU32>,
        cut: Arc<AtomicBool>,
        /// The dialog stays open until the capture stops.
        hang: Arc<AtomicBool>,
        dropped: Arc<AtomicU32>,
    }

    struct ScriptFeed(Script, u32);

    impl Feed for ScriptFeed {
        fn poll(&mut self, picture: &mut Picture) -> Result<(), String> {
            if self.0.cut.load(Ordering::Relaxed) {
                return Err("cut".into());
            }
            let side = self.0.side.load(Ordering::Relaxed);
            if side != self.1 {
                self.1 = side;
                picture.image = Some(Arc::new(Image { width: side, height: side, data: [1, 2, 3, 255].repeat((side * side) as usize) }));
                picture.image_serial += 1;
                picture.cursor = Some(Arc::new(CursorImage { width: 1, height: 1, argb: vec![0xffff_0000] }));
                picture.cursor_at = (1, 1);
                picture.cursor_serial += 1;
            }
            Ok(())
        }
    }

    impl Drop for ScriptFeed {
        fn drop(&mut self) {
            self.0.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    impl Backend for Script {
        fn open(&self, ask: &Ask, hooks: &Hooks<'_>) -> Result<Box<dyn Feed>, OpenError> {
            let n = self.openings.fetch_add(1, Ordering::Relaxed) + 1;
            lock(&self.tokens_seen).push(ask.token.clone());
            (hooks.asking)();
            while self.hang.load(Ordering::Relaxed) {
                if (hooks.cancelled)() {
                    return Err(OpenError::Cancelled);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            let mut answers = lock(&self.answers);
            if !answers.is_empty() {
                return Err(answers.remove(0));
            }
            (hooks.token)(Some(&format!("token-{n}")));
            Ok(Box::new(ScriptFeed(self.clone(), 0)))
        }
    }

    struct Capture(Arc<Shared>, Option<std::thread::JoinHandle<()>>);

    impl Capture {
        fn status(&self) -> CaptureStatus {
            self.0.status.lock().unwrap().clone()
        }

        fn failed(&self) -> bool {
            matches!(self.status(), CaptureStatus::Failed(_))
        }

        fn size(&self) -> Option<(u32, u32)> {
            self.0.latest.lock().unwrap().as_ref().map(|f| (f.width, f.height))
        }
    }

    impl Drop for Capture {
        fn drop(&mut self) {
            self.0.stop.store(true, Ordering::Relaxed);
            self.1.take().unwrap().join().unwrap();
        }
    }

    fn setup(name: &str) -> (Script, Arc<Desk>, std::path::PathBuf) {
        let script = Script::default();
        script.side.store(4, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("projekt-test-portal-{name}-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        (script.clone(), Arc::new(Desk::new(Box::new(script), TokenStore::at(path.clone()))), path)
    }

    fn start(desk: &Arc<Desk>, wanted: &str) -> Capture {
        let shared = Arc::new(Shared::new(CaptureOptions { max_fps: 240.0, ..Default::default() }));
        let (d, s, source) = (desk.clone(), shared.clone(), explicit(wanted).unwrap());
        Capture(shared, Some(std::thread::spawn(move || capture_from(&d, &s, &source))))
    }

    fn wait(done: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        while !done() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(2));
        }
        done()
    }

    #[test]
    fn routing() {
        let key = |s: Option<Source>| s.map(|s| (s.key, s.kinds));
        assert_eq!(key(explicit(" Portal ")), Some(("portal".into(), 3)));
        assert_eq!(key(explicit("portal:  stage")), Some(("portal: stage".into(), 3)));
        assert_eq!(explicit("window: portal"), None);
        assert_eq!(explicit("portal game"), None);
        assert_eq!(explicit(""), None);
        assert_eq!(key(of_wayland("")), Some(("portal".into(), 3)));
        assert_eq!(key(of_wayland("screen:")), Some(("portal".into(), 3)));
        assert_eq!(key(of_wayland("screen: DP-1")), Some(("screen: DP-1".into(), 1)));
        assert_eq!(of_wayland("window: firefox"), None, "XWayland windows stay on X11");
        assert_eq!(of_wayland("firefox"), None);
    }

    #[test]
    fn refusal_is_never_asked_again_until_the_user_acts() {
        let (script, desk, path) = setup("refusal");
        lock(&script.answers).push(OpenError::Refused);
        let first = start(&desk, "portal");
        assert!(wait(|| first.failed()));
        // Rebuilt node, second node: the refusal holds without a new dialog.
        let second = start(&desk, "portal");
        assert!(wait(|| second.failed()));
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(script.openings.load(Ordering::Relaxed), 1);
        drop((first, second));
        // Node turned off and on: asked once more, accepted.
        desk.allow_again("portal");
        let third = start(&desk, "portal");
        assert!(wait(|| third.size().is_some()), "{:?}", third.status());
        assert_eq!(script.openings.load(Ordering::Relaxed), 2);
        drop(third);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn cut_flow_is_an_error_without_a_new_dialog() {
        let (script, desk, path) = setup("cut");
        let capture = start(&desk, "portal");
        assert!(wait(|| matches!(capture.status(), CaptureStatus::Running { .. })));
        script.cut.store(true, Ordering::Relaxed);
        assert!(wait(|| capture.status() == CaptureStatus::Failed("cut".into())));
        assert!(capture.size().is_some(), "the last image stays");
        let again = start(&desk, "portal");
        assert!(wait(|| again.failed()));
        assert_eq!(script.openings.load(Ordering::Relaxed), 1);
        drop((capture, again));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn unavailable_desktop_is_an_error_and_may_be_tried_again() {
        let (script, desk, path) = setup("unavailable");
        lock(&script.answers).push(OpenError::Unavailable("no library".into()));
        let capture = start(&desk, "portal");
        assert!(wait(|| capture.status() == CaptureStatus::Failed("no library".into())));
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(script.openings.load(Ordering::Relaxed), 1, "not retried by itself");
        drop(capture);
        let capture = start(&desk, "portal");
        assert!(wait(|| capture.size().is_some()));
        drop(capture);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn same_source_shares_a_session_and_tokens_are_reused() {
        let (script, desk, path) = setup("shared");
        let (a, b) = (start(&desk, "portal"), start(&desk, "portal"));
        assert!(wait(|| a.size().is_some() && b.size().is_some()));
        assert_eq!(script.openings.load(Ordering::Relaxed), 1);
        let other = start(&desk, "portal: 2");
        assert!(wait(|| other.size().is_some()));
        assert_eq!(script.openings.load(Ordering::Relaxed), 2, "another label is another choice");
        drop((a, b, other));
        assert_eq!(script.dropped.load(Ordering::Relaxed), 2, "sessions closed with their last capture");
        let a = start(&desk, "portal");
        assert!(wait(|| a.size().is_some()));
        assert_eq!(*lock(&script.tokens_seen), [None, None, Some("token-1".to_string())]);
        drop(a);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stopping_while_the_dialog_is_open() {
        let (script, desk, path) = setup("stop");
        script.hang.store(true, Ordering::Relaxed);
        let capture = start(&desk, "portal");
        assert!(wait(|| capture.status() == CaptureStatus::AwaitingUser));
        // Dropping joins the thread: it must end although nobody answered.
        drop(capture);
        script.hang.store(false, Ordering::Relaxed);
        let capture = start(&desk, "portal");
        assert!(wait(|| capture.size().is_some()), "stopping is not a refusal");
        drop(capture);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn size_region_and_cursor_follow() {
        let (script, desk, path) = setup("size");
        let capture = start(&desk, "portal");
        assert!(wait(|| capture.size() == Some((4, 4))));
        let pixel = |x: usize, y: usize| {
            let latest = capture.0.latest.lock().unwrap();
            let f = latest.as_ref().unwrap();
            f.data[(y * f.width as usize + x) * 4..][..4].to_vec()
        };
        assert_eq!(pixel(1, 1), [0, 0, 255, 255], "cursor drawn");
        assert_eq!(pixel(0, 0), [1, 2, 3, 255]);
        // Still source: no new frame, but the cursor setting applies at once.
        let sequence = capture.0.sequence.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(capture.0.sequence.load(Ordering::Relaxed), sequence);
        capture.0.options.lock().unwrap().cursor = false;
        assert!(wait(|| pixel(1, 1) == [1, 2, 3, 255]));
        // The window is resized.
        script.side.store(6, Ordering::Relaxed);
        assert!(wait(|| capture.status() == CaptureStatus::Running { source: "portal".into(), width: 6, height: 6 }));
        // Region outside, then back inside: the session is kept.
        capture.0.options.lock().unwrap().region = Region { x: 50, ..Default::default() };
        assert!(wait(|| capture.failed()));
        capture.0.options.lock().unwrap().region = Region { x: 5, y: 5, width: 0, height: 0 };
        assert!(wait(|| capture.size() == Some((1, 1)) && !capture.failed()));
        assert_eq!(script.openings.load(Ordering::Relaxed), 1);
        drop(capture);
        let _ = std::fs::remove_file(path);
    }
}
