//! What the calibration shows on the chosen screen: a window of its own, over the one of the
//! show, which keeps running untouched underneath. Closing it is all it takes to bring the show
//! back.
//!
//! The images are drawn by the interface, in that window only. They never enter the graph nor the
//! engine: no node, no shared output (NDI, Spout, v4l2loopback) and no export can see them.
//!
//! [`Stage`] is what the other threads see: the measure through a camera asks it for an image and
//! learns when it was on screen.

use std::sync::mpsc::Receiver;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use egui::{Color32, ColorImage, Key, Modifiers, Rect, TextureHandle, TextureOptions, ViewportBuilder, ViewportId, WindowLevel, pos2, vec2};
use projekt_graph::structured_light::{Pattern, PatternSettings};
use projekt_i18n::t;

use crate::screens::Screen;
use crate::theme;

/// Time left to leave the computer or to start the recording.
pub const COUNTDOWN: Duration = Duration::from_secs(5);
/// Black kept after the sequence, so that a video holds all of its end.
const TAIL: Duration = Duration::from_millis(1500);
/// Time a window may take to cover its screen.
pub(super) const OPENING: Duration = Duration::from_secs(5);
/// Time left to a window to reach its screen before another number is tried.
pub(super) const PLACING: Duration = Duration::from_millis(1200);
/// The size must hold for this long before anything is projected.
const STEADY: Duration = Duration::from_millis(400);
/// Part of a step an image may be late by: past it, the video would be refused.
const LATE: f64 = 0.3;
const WATCH: Duration = Duration::from_millis(700);

/// Lists the screens of the machine.
pub type Detect = fn() -> Vec<Screen>;

/// Marks of the control card, in parts of the image, from left to right and top to bottom.
pub const TARGETS: [[f64; 2]; 9] =
    [[0.15, 0.15], [0.5, 0.15], [0.85, 0.15], [0.15, 0.5], [0.5, 0.5], [0.85, 0.5], [0.15, 0.85], [0.5, 0.85], [0.85, 0.85]];
/// Lines of the control card across and down.
pub const CARD_LINES: [u32; 2] = [16, 9];

/// An image of the calibration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slide {
    Black,
    /// White, with a border: to place the camera.
    Framing,
    Pattern(Pattern),
    /// Grid and numbered marks, to judge a measurement.
    Card,
}

impl Slide {
    /// Level of a pixel, 0 to 255 (the numbers drawn over the images are left out).
    pub fn level(self, settings: &PatternSettings, x: u32, y: u32) -> u8 {
        let size = [settings.width, settings.height];
        let edge = x.min(y).min(size[0] - 1 - x.min(size[0] - 1)).min(size[1] - 1 - y.min(size[1] - 1));
        let lit = match self {
            Self::Black => false,
            Self::Pattern(pattern) => pattern.is_lit(settings, x, y),
            Self::Framing => {
                let line = (size[1] / 120).max(2);
                !(2 * line..4 * line).contains(&edge)
            }
            Self::Card => {
                let line = (size[1] / 360).max(1);
                let on_line = |at: u32, size: u32, count: u32| {
                    let near = (u64::from(at) * u64::from(count) + u64::from(size) / 2) / u64::from(size);
                    at.abs_diff((near * u64::from(size) / u64::from(count)) as u32) < line
                };
                let on_mark = TARGETS.iter().any(|mark| {
                    let away = |k: usize, at: u32| at.abs_diff((mark[k] * f64::from(size[k])) as u32);
                    let (dx, dy) = (away(0, x), away(1, y));
                    let reach = size[1] / 24;
                    dx.max(dy) < reach && dx.min(dy) < 2 * line
                });
                edge < 2 * line || on_line(x, size[0], CARD_LINES[0]) || on_line(y, size[1], CARD_LINES[1]) || on_mark
            }
        };
        if lit { 255 } else { 0 }
    }

    /// The image to stretch over the window without smoothing: one texel per pixel, except along
    /// the sides where nothing changes.
    fn image(self, settings: &PatternSettings) -> ColorImage {
        let [w, h] = match self {
            Self::Black | Self::Pattern(Pattern::Black | Pattern::White) => [1, 1],
            Self::Pattern(Pattern::Columns { .. }) => [settings.width, 1],
            Self::Pattern(Pattern::Rows { .. }) => [1, settings.height],
            Self::Framing | Self::Card => [settings.width, settings.height],
        };
        let pixels = (0..h).flat_map(|y| (0..w).map(move |x| Color32::from_gray(self.level(settings, x, y)))).collect();
        ColorImage::new([w as usize, h as usize], pixels)
    }
}

/// Why a projection ended before its time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    /// Escape, or the window closed by the user.
    Asked,
    /// The screen is gone, or its resolution changed.
    ScreenLost,
    /// The window never covered the screen.
    NotFullscreen,
    /// The computer could not keep the pace.
    Late,
}

impl Stop {
    pub fn text(self) -> String {
        match self {
            Self::Asked => t!("calibration.stop.asked"),
            Self::ScreenLost => t!("calibration.stop.screen_lost"),
            Self::NotFullscreen => t!("calibration.stop.not_fullscreen"),
            Self::Late => t!("calibration.stop.late"),
        }
    }
}

#[derive(Debug)]
struct StageState {
    open: bool,
    /// Image asked for, and its number.
    wanted: (u64, Slide),
    shown: Option<(u64, Slide, Instant)>,
    settings: PatternSettings,
}

/// The projection as the other threads see it.
#[derive(Debug)]
pub struct Stage {
    state: Mutex<StageState>,
    changed: Condvar,
}

impl Default for Stage {
    fn default() -> Self {
        let state = StageState { open: false, wanted: (0, Slide::Black), shown: None, settings: PatternSettings::default() };
        Self { state: Mutex::new(state), changed: Condvar::new() }
    }
}

impl Stage {
    fn state(&self) -> MutexGuard<'_, StageState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn open(&self, settings: PatternSettings) {
        let mut state = self.state();
        (state.open, state.settings, state.shown) = (true, settings, None);
        state.wanted = (state.wanted.0 + 1, Slide::Black);
    }

    pub fn close(&self) {
        let mut state = self.state();
        (state.open, state.shown) = (false, None);
        self.changed.notify_all();
    }

    pub fn is_open(&self) -> bool {
        self.state().open
    }

    /// Asks for an image; gives its number.
    pub fn want(&self, slide: Slide) -> u64 {
        let mut state = self.state();
        state.wanted = (state.wanted.0 + 1, slide);
        state.wanted.0
    }

    pub fn wanted(&self) -> (u64, Slide) {
        self.state().wanted
    }

    /// Called when an image was given to the screen.
    pub fn mark_shown(&self, number: u64, slide: Slide, at: Instant) {
        let mut state = self.state();
        if state.open && state.shown.is_none_or(|s| (s.0, s.1) != (number, slide)) {
            state.shown = Some((number, slide, at));
            self.changed.notify_all();
        }
    }

    /// Waits for image `number` to be on screen, and tells since when. `None` if the projection
    /// stopped or if nothing came in time.
    pub fn wait_shown(&self, number: u64, timeout: Duration) -> Option<Instant> {
        let limit = Instant::now() + timeout;
        let mut state = self.state();
        loop {
            if !state.open {
                return None;
            }
            if let Some((n, _, at)) = state.shown
                && n >= number
            {
                return Some(at);
            }
            let left = limit.checked_duration_since(Instant::now())?;
            state = self.changed.wait_timeout(state, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// What is on screen now, with the settings of its patterns.
    pub fn on_screen(&self) -> Option<(Slide, PatternSettings)> {
        let state = self.state();
        state.shown.filter(|_| state.open).map(|s| (s.1, state.settings))
    }
}

/// What a projection does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Program {
    Still(Slide),
    /// Countdown, sequence at a steady pace, then black.
    Film { from: Option<Instant>, step: Option<usize> },
    /// The images asked through the [`Stage`].
    OnDemand,
}

/// What to project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Framing,
    Card,
    /// The whole sequence, for a camera with its own clock.
    Film,
    /// One image after the other, at the pace of a camera seen by the computer.
    Measure,
}

/// News of a projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The window covers its screen, which has this many pixels.
    Ready([u32; 2]),
    /// The sequence was projected to its end.
    Finished,
    Stopped(Stop),
}

/// What the window tells at each frame.
#[derive(Debug, Clone, Copy)]
struct Seen {
    now: Instant,
    /// Size of the window, in real pixels.
    pixels: [u32; 2],
    covers_screen: bool,
    stop_asked: bool,
}

/// What to draw this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Drawn {
    number: u64,
    slide: Slide,
    seconds_left: Option<u32>,
}

/// Pace of a projection, without any window: what to show and when to stop.
#[derive(Debug)]
struct Course {
    purpose: Purpose,
    program: Program,
    settings: PatternSettings,
    sequence: Vec<Pattern>,
    opened: Instant,
    /// Size of the window and time since it has it.
    size: Option<([u32; 2], Instant)>,
    ready: bool,
}

impl Course {
    fn new(purpose: Purpose, settings: PatternSettings, now: Instant) -> Self {
        let program = match purpose {
            Purpose::Framing => Program::Still(Slide::Framing),
            Purpose::Card => Program::Still(Slide::Card),
            Purpose::Film => Program::Film { from: None, step: None },
            Purpose::Measure => Program::OnDemand,
        };
        Self { purpose, program, settings, sequence: Vec::new(), opened: now, size: None, ready: false }
    }

    fn advance(&mut self, seen: Seen, stage: &Stage) -> (Drawn, Option<Event>) {
        let black = Drawn { number: 0, slide: Slide::Black, seconds_left: None };
        if seen.stop_asked {
            return (black, Some(Event::Stopped(Stop::Asked)));
        }
        if self.size.is_none_or(|(s, _)| s != seen.pixels) {
            self.size = Some((seen.pixels, seen.now));
        }
        if !self.ready {
            let steady = self.size.is_some_and(|(_, since)| seen.now - since >= STEADY);
            if !(steady && seen.covers_screen) {
                let late = seen.now - self.opened > OPENING;
                return (black, late.then_some(Event::Stopped(Stop::NotFullscreen)));
            }
            // The real size of the window decides: a pattern must fall on whole pixels.
            [self.settings.width, self.settings.height] = seen.pixels;
            self.sequence = self.settings.sequence();
            if self.sequence.is_empty() {
                return (black, Some(Event::Stopped(Stop::NotFullscreen)));
            }
            self.ready = true;
            stage.open(self.settings);
            return (black, Some(Event::Ready(seen.pixels)));
        }
        if seen.pixels != [self.settings.width, self.settings.height] {
            return (black, Some(Event::Stopped(Stop::ScreenLost)));
        }
        match &mut self.program {
            Program::Still(slide) => (Drawn { slide: *slide, ..black }, None),
            Program::OnDemand => {
                let (number, slide) = stage.wanted();
                (Drawn { number, slide, seconds_left: None }, None)
            }
            Program::Film { from, step } => {
                let start = *from.get_or_insert(seen.now + COUNTDOWN);
                if seen.now < start && step.is_none() {
                    let left = (start - seen.now).as_secs_f64().ceil() as u32;
                    return (Drawn { seconds_left: Some(left), ..black }, None);
                }
                let elapsed = seen.now.saturating_duration_since(start).as_secs_f64();
                let (pace, count) = (self.settings.step_seconds, self.sequence.len());
                let next = step.map_or(0, |s| s + 1);
                if *step == Some(count) {
                    let over = elapsed >= self.settings.duration() + TAIL.as_secs_f64();
                    return (black, over.then_some(Event::Finished));
                }
                let behind = elapsed - next as f64 * pace;
                if behind >= 0.0 {
                    // A late or a missing image would spoil the video.
                    if next < count && behind > LATE * pace {
                        return (black, Some(Event::Stopped(Stop::Late)));
                    }
                    *step = Some(next);
                }
                let slide = step.and_then(|s| self.sequence.get(s)).map_or(Slide::Black, |p| Slide::Pattern(*p));
                (Drawn { slide, ..black }, None)
            }
        }
    }

    /// Part of the sequence already projected.
    fn progress(&self) -> Option<f32> {
        match self.program {
            Program::Film { step, .. } => Some(step.map_or(0.0, |s| s as f32 / self.sequence.len().max(1) as f32).min(1.0)),
            _ => None,
        }
    }
}

/// The window of the projection. Dropping it brings the show back.
pub struct Projection {
    course: Course,
    stage: Arc<Stage>,
    screen: Screen,
    /// Index of the screen, for the window.
    index: usize,
    /// Number of screens, and of the other numbers tried.
    count: usize,
    tries: usize,
    /// Tells when the screen is gone. The thread behind it ends with `_alive`.
    gone: Receiver<()>,
    _alive: Arc<()>,
    textures: Vec<(Slide, TextureHandle)>,
    /// F10 was pressed in the window.
    pub performance_asked: bool,
}

impl Drop for Projection {
    fn drop(&mut self) {
        self.stage.close();
    }
}

impl Projection {
    /// `index`: the one of the screen in the list of `screens`, given by `detect`.
    pub fn new(ctx: &egui::Context, purpose: Purpose, settings: PatternSettings, screens: &[Screen], index: usize, detect: Detect, stage: Arc<Stage>) -> Self {
        let screen = screens[index].clone();
        let alive = Arc::new(());
        let gone = watch(screen.clone(), detect, &alive, ctx.clone());
        ctx.request_repaint();
        let course = Course::new(purpose, settings, Instant::now());
        Self { course, stage, screen, index, count: screens.len(), tries: 0, gone, _alive: alive, textures: Vec::new(), performance_asked: false }
    }

    pub fn purpose(&self) -> Purpose {
        self.course.purpose
    }

    /// Whether the image is on screen, its size known.
    pub fn is_ready(&self) -> bool {
        self.course.ready
    }

    /// Settings of the patterns; their size is the one of the screen once it is covered.
    pub fn settings(&self) -> PatternSettings {
        self.course.settings
    }

    pub fn progress(&self) -> Option<f32> {
        self.course.progress()
    }

    /// Shows the window for this frame. The projection is over after a [`Event::Stopped`] or a
    /// [`Event::Finished`]: drop it.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Event> {
        // Nothing may be projected any more: not even one frame.
        if self.gone.try_recv() == Ok(()) {
            return Some(Event::Stopped(Stop::ScreenLost));
        }
        let scale = ctx.native_pixels_per_point().unwrap_or(1.0);
        // The window system may number the screens in another order than our list: when the window
        // opened elsewhere, the other numbers are tried. It stays black meanwhile.
        let tries = if self.course.ready { self.tries } else { (self.course.opened.elapsed().as_millis() / PLACING.as_millis()) as usize };
        self.tries = tries;
        let mut builder = crate::icon::apply(ViewportBuilder::default())
            .with_title(t!("calibration.projection.title"))
            .with_decorations(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_monitor((self.index + tries) % self.count.max(1));
        if self.screen.width > 0 {
            // Without a window manager, nobody grants the fullscreen: the window opens at its place.
            builder = builder
                .with_position(pos2(self.screen.x as f32, self.screen.y as f32) / scale)
                .with_inner_size(vec2(self.screen.width as f32, self.screen.height as f32) / scale);
        }
        let mut event = None;
        let mut drawn = None;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("projekt-calibration"), builder, |ui, _class| {
            let area = ui.ctx().viewport_rect();
            let pixels = (area.size() * ui.ctx().pixels_per_point()).round();
            let scale = ui.ctx().pixels_per_point();
            let (closed, escape, performance, monitor, outer) = ui.ctx().input_mut(|i| {
                (
                    i.viewport().close_requested(),
                    i.consume_key(Modifiers::NONE, Key::Escape),
                    i.consume_key(Modifiers::NONE, Key::F10),
                    i.viewport().monitor_size,
                    i.viewport().outer_rect,
                )
            });
            self.performance_asked |= performance;
            let seen = Seen {
                now: Instant::now(),
                pixels: [pixels.x as u32, pixels.y as u32],
                covers_screen: covers(&self.screen, pixels, outer.map(|r| r.min.to_vec2() * scale), monitor.map(|m| m * scale)),
                stop_asked: closed || escape || performance,
            };
            let (what, news) = self.course.advance(seen, &self.stage);
            event = news;
            drawn = Some(what);
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
            ui.painter().rect_filled(area, 0.0, Color32::BLACK);
            self.paint(ui, area, what);
        });
        // The window was given to the screen on the way out of the call above.
        if let Some(Drawn { number, slide, .. }) = drawn
            && self.course.ready
            && event.is_none()
        {
            self.stage.mark_shown(number, slide, Instant::now());
        }
        ctx.request_repaint();
        event
    }

    fn paint(&mut self, ui: &egui::Ui, area: Rect, drawn: Drawn) {
        let painter = ui.painter();
        let small = area.height() / 24.0;
        if let Some(seconds) = drawn.seconds_left {
            let font = egui::FontId::proportional(area.height() / 4.0);
            painter.text(area.center(), egui::Align2::CENTER_CENTER, seconds.to_string(), font, Color32::from_gray(120));
            return;
        }
        if drawn.slide == Slide::Black {
            return;
        }
        let settings = self.course.settings;
        let texture = match self.textures.iter().find(|(s, _)| *s == drawn.slide) {
            Some((_, texture)) => texture.id(),
            None => {
                let texture = ui.ctx().load_texture("calibration-slide", drawn.slide.image(&settings), TextureOptions::NEAREST);
                let id = texture.id();
                self.textures.push((drawn.slide, texture));
                id
            }
        };
        painter.image(texture, area, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        match drawn.slide {
            Slide::Framing => {
                let text = t!("calibration.projection.framing");
                let galley = painter.layout(text, egui::FontId::proportional(small), Color32::BLACK, area.width() * 0.7);
                painter.galley(area.center() - galley.size() / 2.0, galley, Color32::BLACK);
            }
            Slide::Card => {
                for (i, mark) in TARGETS.iter().enumerate() {
                    let at = area.min + area.size() * vec2(mark[0] as f32, mark[1] as f32) + egui::Vec2::splat(small * 0.35);
                    painter.text(at, egui::Align2::LEFT_TOP, (i + 1).to_string(), egui::FontId::proportional(small), theme::WARNING);
                }
            }
            _ => {}
        }
    }
}

/// Watches the screens from a thread (it may run a command): tells once when `screen` is gone.
fn watch(screen: Screen, detect: Detect, alive: &Arc<()>, ctx: egui::Context) -> Receiver<()> {
    let (tell, news) = std::sync::mpsc::channel();
    let alive = Arc::downgrade(alive);
    let spawned = std::thread::Builder::new().name("projekt-calibration-screens".into()).spawn(move || {
        while alive.strong_count() > 0 {
            std::thread::sleep(WATCH);
            if !is_present(&screen, &detect()) {
                let _ = tell.send(());
                ctx.request_repaint();
                return;
            }
        }
    });
    if let Err(e) = spawned {
        log::warn!("calibration: screens not watched: {e}");
    }
    news
}

/// Whether a window is exactly over a screen, in real pixels. `at` is its position and `monitor`
/// the size of the monitor it is on, when the window system tells them.
pub(super) fn covers(screen: &Screen, size: egui::Vec2, at: Option<egui::Vec2>, monitor: Option<egui::Vec2>) -> bool {
    let same = |a: egui::Vec2, b: egui::Vec2| (a - b).abs().max_elem() <= 2.0;
    let known = screen.width > 0;
    let placed = !known || at.is_none_or(|at| same(at, vec2(screen.x as f32, screen.y as f32)));
    let sized = known && same(size, vec2(screen.width as f32, screen.height as f32));
    placed && (sized || monitor.map_or(!known, |m| same(m, size)))
}

/// Whether a screen is still there, as it was.
fn is_present(screen: &Screen, screens: &[Screen]) -> bool {
    // A detection that failed gives a screen without size: it proves nothing.
    if screens.iter().all(|s| s.width == 0) {
        return true;
    }
    screens.iter().any(|s| Screen { main: screen.main, ..s.clone() } == *screen)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [u32; 2] = [640, 400];

    struct Run {
        course: Course,
        stage: Stage,
        start: Instant,
        seen: Seen,
    }

    impl Run {
        /// A projection whose window just covered its screen.
        fn ready(purpose: Purpose) -> Self {
            let start = Instant::now();
            let seen = Seen { now: start, pixels: SIZE, covers_screen: true, stop_asked: false };
            let mut run = Self { course: Course::new(purpose, PatternSettings::default(), start), stage: Stage::default(), start, seen };
            assert_eq!(run.at(0.0).1, None);
            assert_eq!(run.at(0.5).1, Some(Event::Ready(SIZE)));
            run
        }

        fn at(&mut self, seconds: f64) -> (Drawn, Option<Event>) {
            self.seen.now = self.start + Duration::from_secs_f64(seconds);
            self.course.advance(self.seen, &self.stage)
        }
    }

    #[test]
    fn the_sequence_follows_the_countdown_at_the_size_of_the_screen() {
        let mut run = Run::ready(Purpose::Film);
        assert_eq!(run.at(0.6).0.seconds_left, Some(5));
        assert_eq!(run.at(3.2).0.seconds_left, Some(3));
        let settings = run.course.settings;
        assert_eq!([settings.width, settings.height], SIZE);
        let sequence = settings.sequence();
        let (mut shown, mut time) = (Vec::new(), 5.59);
        let event = loop {
            time += 0.016;
            match run.at(time) {
                (_, Some(event)) => break event,
                (drawn, None) => {
                    if let Slide::Pattern(p) = drawn.slide {
                        shown.push(p);
                    }
                }
            }
        };
        assert_eq!(event, Event::Finished);
        assert!((time - 5.6 - settings.duration() - TAIL.as_secs_f64()).abs() < 0.05, "{time}");
        // Every step, in order: 25 frames each, give or take one.
        let mut frames = shown.iter();
        for step in &sequence {
            assert!(frames.by_ref().take(24).all(|p| p == step));
            while frames.clone().next() == Some(step) && frames.len() % 25 != 0 {
                frames.next();
            }
        }
    }

    #[test]
    fn a_late_computer_is_told_instead_of_spoiling_the_video() {
        let mut run = Run::ready(Purpose::Film);
        run.at(0.6);
        assert_eq!(run.at(5.61).1, None);
        assert_eq!(run.at(6.05).1, None);
        assert_eq!(run.at(6.9).1, Some(Event::Stopped(Stop::Late)));
    }

    #[test]
    fn anything_wrong_ends_the_projection() {
        for purpose in [Purpose::Framing, Purpose::Card, Purpose::Film, Purpose::Measure] {
            let mut run = Run::ready(purpose);
            assert_eq!(run.at(0.6).1, None);
            run.seen.stop_asked = true;
            assert_eq!(run.at(0.7).1, Some(Event::Stopped(Stop::Asked)));
            let mut run = Run::ready(purpose);
            run.seen.pixels = [800, 600];
            assert_eq!(run.at(0.6), (Drawn { number: 0, slide: Slide::Black, seconds_left: None }, Some(Event::Stopped(Stop::ScreenLost))));
        }
        let now = Instant::now();
        let mut course = Course::new(Purpose::Film, PatternSettings::default(), now);
        let seen = Seen { now: now + Duration::from_secs(6), pixels: SIZE, covers_screen: false, stop_asked: false };
        assert_eq!(course.advance(seen, &Stage::default()).1, Some(Event::Stopped(Stop::NotFullscreen)));
    }

    #[test]
    fn an_unplugged_or_changed_screen_is_noticed() {
        let screen = |name: &str, width| Screen { name: name.into(), width, height: 1080, x: 0, y: 0, main: false };
        let projector = screen("HDMI-1", 1920);
        assert!(is_present(&projector, &[screen("DP-1", 2560), Screen { main: true, ..projector.clone() }]));
        assert!(!is_present(&projector, &[screen("DP-1", 1920)]));
        assert!(!is_present(&projector, &[screen("HDMI-1", 1280)]));
        assert!(is_present(&projector, &[screen("?", 0)]));
    }

    #[test]
    fn nothing_is_projected_on_another_screen() {
        let screen = Screen { name: "HDMI-1".into(), width: 1920, height: 1080, x: 2560, y: 0, main: false };
        let (size, here, away) = (vec2(1920.0, 1080.0), Some(vec2(2560.0, 0.0)), Some(vec2(0.0, 0.0)));
        assert!(covers(&screen, size, here, Some(size)) && covers(&screen, size, None, None));
        // Same size, wrong place; right place, not the whole screen.
        assert!(!covers(&screen, size, away, Some(size)));
        assert!(!covers(&screen, vec2(960.0, 540.0), here, Some(size)));
        // The desktop scales its screens: the monitor decides.
        assert!(covers(&screen, vec2(2880.0, 1620.0), None, Some(vec2(2880.0, 1620.0))));
        let unknown = Screen { width: 0, height: 0, ..screen };
        assert!(covers(&unknown, size, away, Some(size)) && !covers(&unknown, vec2(960.0, 540.0), None, Some(size)));
    }

    #[test]
    fn the_other_threads_learn_what_is_on_screen() {
        let stage = Arc::new(Stage::default());
        assert_eq!(stage.wait_shown(1, Duration::from_secs(5)), None, "closed: no wait");
        stage.open(PatternSettings::default());
        let number = stage.want(Slide::Framing);
        assert_eq!(stage.wait_shown(number, Duration::from_millis(5)), None);
        let other = stage.clone();
        let waiting = std::thread::spawn(move || other.wait_shown(number, Duration::from_secs(20)).is_some());
        stage.mark_shown(number, Slide::Framing, Instant::now());
        assert!(waiting.join().unwrap());
        assert_eq!(stage.on_screen().unwrap().0, Slide::Framing);
        let other = stage.clone();
        let waiting = std::thread::spawn(move || other.wait_shown(number + 1, Duration::from_secs(20)));
        stage.close();
        assert_eq!(waiting.join().unwrap(), None);
        assert!(stage.on_screen().is_none());
    }

    #[test]
    fn the_images_fall_on_whole_pixels() {
        let settings = PatternSettings { width: 640, height: 400, ..Default::default() };
        let pattern = Pattern::Columns { bit: 0, inverse: false };
        let image = Slide::Pattern(pattern).image(&settings);
        assert_eq!(image.size, [640, 1]);
        assert!((0..640).all(|x| (image[(x, 0)] == Color32::WHITE) == pattern.is_lit(&settings, x as u32, 300)));
        assert_eq!(Slide::Pattern(Pattern::Rows { bit: 1, inverse: true }).image(&settings).size, [1, 400]);
        let card = Slide::Card.image(&settings);
        assert_eq!(card.size, [640, 400]);
        assert_eq!((card[(0, 0)], card[(320, 200)]), (Color32::WHITE, Color32::WHITE));
        let framing = Slide::Framing.image(&settings);
        assert_eq!((framing[(0, 0)], framing[(7, 200)], framing[(320, 200)]), (Color32::WHITE, Color32::BLACK, Color32::WHITE));
    }
}
