//! Framing window: walk through a 3D scene to place the camera of a render node (3D render,
//! 3D relief, lidar) or of a Camera 3D, instead of typing values.
//!
//! - Flight (Blender, Unreal): right button held in the view = mouse look; the PHYSICAL keys
//!   W A S D (Z Q S D on AZERTY) move, Space goes up, Shift goes down, Q / E (A / E on AZERTY)
//!   roll; the wheel during the flight sets the speed, Ctrl slows down. Movements follow the
//!   elapsed time, whatever the frame rate. The distance to the target is kept.
//! - Orbit (Blender): middle button dragged = turn around the target, Shift + middle button =
//!   pan, wheel = zoom, F = back to the origin.
//!
//! The values are written in the Camera 3D linked to the `camera` input of the render node, else
//! in the render node itself, through the history: a whole navigation gesture (from the press to
//! the release, or a burst of wheel notches) is a single undo step. A parameter bound to a channel
//! is not written. When a trajectory drives the Camera 3D, the navigation is a preview (engine
//! parameter overrides) until a key is set: the playback goes on.
//!
//! The pure camera math is in [`camera`], the choice of the nodes in [`target`].

pub mod camera;
pub mod gizmo;
#[path = "./projector_align.rs"]
pub mod projector_align;
pub mod target;

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use egui::{Color32, Context, CursorGrab, Event, Id, Key, MouseWheelUnit, PointerButton, Rect, RichText, Sense, TextureId, Ui, UiBuilder, Vec2, ViewportCommand, pos2, vec2};
use projekt_engine::Engine;
use projekt_engine::cues::ParamOverrides;
use projekt_graph::camera::{CameraInterpolation, CameraSettings, add_view, interpolate_settings, remove_key, remove_view, rename_view, sample_path, set_key, smoothstep, write_path, write_views};
use projekt_graph::{Command, Graph, History, NodeId, ParamValue, registry};

use crate::preview_modes::Clock;
use crate::{sync, theme};
use camera::Motion;
use target::Target;

/// Roll speed of the Q / E keys (degrees per second).
const ROLL_SPEED: f32 = 60.0;
/// Speed factor while Ctrl is held.
const SLOW_FACTOR: f32 = 0.2;
/// A right press released sooner than this (seconds) is a click: the flight stays on until the
/// next click, Escape or a left click.
const CLICK_TIME: f64 = 0.3;
/// The movement starts at this fraction of the speed and reaches it after [`RAMP_TIME`].
const RAMP_START: f32 = 0.25;
/// Seconds of continuous movement to reach the full speed.
const RAMP_TIME: f32 = 1.5;
/// Factor of the speed for going up and down (Space / Shift).
const VERTICAL_FACTOR: f32 = 0.5;
/// A pointer position this close to the centre of the view (points) is the landing of the warp
/// that brings the cursor back during a flight, not a movement of the mouse.
const WARP_TOLERANCE: f32 = 1.5;
/// Speed factor per wheel notch during the flight.
const SPEED_STEP: f32 = 1.25;
/// Bounds of the flight speed (scene units per second).
const SPEED_RANGE: (f32, f32) = (0.01, 500.0);
/// Wheel notches closer than this (seconds) belong to the same gesture.
const WHEEL_BURST: f64 = 0.4;
/// Points of a wheel movement given in points, per notch.
const POINTS_PER_NOTCH: f32 = 50.0;

/// True for the nodes that get a framing window (button of the parameters panel).
pub fn can_frame(kind: &str) -> bool {
    target::can_frame(kind)
}

/// Button of the parameters panel opening the framing window of `node`.
pub fn open_button(ui: &mut Ui, framing: &mut Framing, kind: &str, node: NodeId) {
    projector_align::open_button(ui, &mut framing.align, kind, node);
    if !can_frame(kind) {
        return;
    }
    let label = format!("{} {}", egui_phosphor::regular::VIDEO_CAMERA, projekt_i18n::t!("framing.open"));
    if ui.button(label).on_hover_text(projekt_i18n::t!("framing.open_tooltip")).clicked() {
        framing.open(node);
    }
    ui.add_space(theme::SPACE_XS);
}

/// Clock showing the project time `t` at `now`, paused or not.
pub fn clock_at(t: f64, paused: bool, now: Instant) -> Option<Clock> {
    let start = now.checked_sub(Duration::from_secs_f64(t.max(0.0)))?;
    let mut clock = Clock::new(start);
    clock.set_paused(paused, now);
    Some(clock)
}

/// Input of the view for one frame, read from egui (see [`Input::read`]).
#[derive(Debug, Clone, Default)]
pub struct Input {
    /// Seconds since the previous frame.
    pub dt: f32,
    /// Pointer over the view.
    pub hovered: bool,
    /// Left button (without Alt, which orbits) held / pressed / released this frame: the
    /// flight button.
    pub left_down: bool,
    pub left_pressed: bool,
    pub left_released: bool,
    /// Right button pressed this frame (ends a flight).
    pub right_pressed: bool,
    /// Drag of the middle button this frame (points), if any.
    pub middle_drag: Option<Vec2>,
    /// Middle button held, or Alt + left button (a drag may not have started yet).
    pub middle_down: bool,
    /// A text field of the window has the keyboard: the keys are not flight keys.
    pub typing: bool,
    /// Movement of the mouse this frame (points, raw motion when available).
    pub mouse_delta: Vec2,
    pub shift: bool,
    pub ctrl: bool,
    /// Wheel notches (positive: away from the user).
    pub wheel: f32,
    /// Physical keys: (key, pressed, repeat).
    pub keys: Vec<(Key, bool, bool)>,
    /// Height of the view (points).
    pub view_height: f32,
    /// The application window lost the focus: every key is released.
    pub focus_lost: bool,
}

impl Input {
    /// Reads the input of the frame for the view `response`. During a `flying` frame the
    /// cursor is warped back to the centre of the view: only the raw motion of the mouse counts.
    ///
    /// `pointer` carries the last pointer position from one frame to the next (flight only).
    pub fn read(ctx: &Context, response: &egui::Response, flying: bool, pointer: &mut Option<egui::Pos2>) -> Self {
        let centre = response.rect.center();
        // Read outside of `ctx.input`: the response queries the context itself.
        let typing = ctx.text_edit_focused() && !response.has_focus();
        let hovered = response.contains_pointer();
        let alt = ctx.input(|i| i.modifiers.alt);
        // Alt + left button stands for the middle button (mice and touchpads without one).
        let middle_drag = (response.dragged_by(PointerButton::Middle) || (alt && response.dragged_by(PointerButton::Primary))).then(|| response.drag_delta());
        let view_height = response.rect.height();
        ctx.input(|i| {
            let mut input = Input {
                dt: i.unstable_dt.clamp(0.0, 0.1),
                hovered,
                left_down: i.pointer.primary_down() && !alt,
                left_pressed: i.pointer.primary_pressed() && !alt,
                left_released: i.pointer.primary_released(),
                right_pressed: i.pointer.secondary_pressed(),
                middle_drag,
                middle_down: i.pointer.middle_down() || (alt && i.pointer.primary_down()),
                typing,
                shift: i.modifiers.shift,
                ctrl: i.modifiers.ctrl || i.modifiers.command,
                view_height,
                focus_lost: i.viewport().focused == Some(false),
                ..Default::default()
            };
            let mut raw = None::<Vec2>;
            // Without raw motion, the flight adds up the pointer moves of the frame, except the
            // jumps back to the centre caused by the warp (they land within a pixel of it).
            let mut moves = Vec2::ZERO;
            for e in &i.events {
                match e {
                    Event::MouseMoved(d) => *raw.get_or_insert(Vec2::ZERO) += *d,
                    Event::PointerMoved(p) => {
                        let warped = (*p - centre).length() < WARP_TOLERANCE;
                        if let Some(prev) = *pointer
                            && !warped
                        {
                            moves += *p - prev;
                        }
                        *pointer = Some(*p);
                    }
                    Event::MouseWheel { unit, delta, .. } => {
                        input.wheel += match unit {
                            MouseWheelUnit::Point => delta.y / POINTS_PER_NOTCH,
                            MouseWheelUnit::Line => delta.y,
                            MouseWheelUnit::Page => delta.y * 3.0,
                        }
                    }
                    Event::Key { key, physical_key, pressed, repeat, .. } => input.keys.push((physical_key.unwrap_or(*key), *pressed, *repeat)),
                    _ => {}
                }
            }
            input.mouse_delta = match raw.filter(|d| *d != Vec2::ZERO) {
                Some(d) => d,
                None if flying => moves,
                None => i.pointer.delta(),
            };
            if !flying {
                *pointer = None;
            }
            input
        })
    }
}

/// What the navigation did on a frame.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Step {
    /// The view moved (a fade in progress is cancelled).
    pub moved: bool,
    /// A gesture is in progress (button, key or wheel burst): its writes form one undo step.
    pub active: bool,
}

/// Navigation state of the view: flight, held keys, speed.
#[derive(Debug, Clone)]
pub struct Navigator {
    /// Flight speed (scene units per second).
    pub speed: f32,
    /// Degrees per point of mouse movement (look and orbit).
    pub sensitivity: f32,
    /// Flight on: since a right press in the view, while the button is held, or until the next
    /// click when the press was a click (`sticky`).
    pub flying: bool,
    /// The flight was started by a click: it lasts without holding the button.
    sticky: bool,
    /// Time of the right press that started the flight.
    pressed_at: f64,
    /// Seconds of continuous movement (speed ramp).
    moving_for: f32,
    /// Physical keys held (pressed while the view had the keyboard).
    held: BTreeSet<Key>,
    /// Time of the last wheel notch (seconds, from `now`).
    last_wheel: Option<f64>,
}

impl Default for Navigator {
    fn default() -> Self {
        Self { speed: 0.5, sensitivity: 0.1, flying: false, sticky: false, pressed_at: 0.0, moving_for: 0.0, held: BTreeSet::new(), last_wheel: None }
    }
}

/// Keys of the flight (physical positions of a QWERTY keyboard).
const FLIGHT_KEYS: [Key; 7] = [Key::W, Key::A, Key::S, Key::D, Key::Q, Key::E, Key::Space];

impl Navigator {
    /// True while the view wants the keyboard: pointer over it, flight or keys held.
    pub fn wants_keyboard(&self, hovered: bool) -> bool {
        hovered || self.flying || !self.held.is_empty()
    }

    fn held(&self, k: Key) -> f32 {
        if self.held.contains(&k) { 1.0 } else { 0.0 }
    }

    /// One frame of navigation from `s`, at the time `now` (seconds). Returns the new settings.
    pub fn step(&mut self, s: &CameraSettings, input: &Input, now: f64) -> (CameraSettings, Step) {
        let mut out = *s;
        let mut step = Step::default();
        // Flight: a left press in the view starts it. Held, it lasts while the button is; a
        // click keeps it on (the view takes the mouse) until Escape or a right click.
        let escape = input.keys.iter().any(|&(k, pressed, _)| k == Key::Escape && pressed);
        if self.flying && (input.focus_lost || escape || input.right_pressed) {
            self.stop_flight();
        } else if !self.flying && input.hovered && input.left_pressed {
            self.flying = true;
            self.sticky = false;
            self.pressed_at = now;
        }
        if self.flying && !self.sticky && (input.left_released || !input.left_down) {
            if input.left_released && now - self.pressed_at < CLICK_TIME {
                self.sticky = true;
            } else {
                self.stop_flight();
            }
        }
        let keyboard = (input.hovered && !input.typing) || self.flying;
        let mut recenter = false;
        for &(k, pressed, repeat) in &input.keys {
            if !pressed {
                self.held.remove(&k);
            } else if keyboard && !repeat {
                if FLIGHT_KEYS.contains(&k) {
                    self.held.insert(k);
                } else if k == Key::F && !self.flying {
                    recenter = true;
                }
            }
        }
        if input.focus_lost || !keyboard {
            self.held.clear();
        }
        if recenter {
            out = camera::recenter(&out);
        }
        // Mouse: look during the flight, orbit or pan with the middle button.
        if self.flying {
            let d = input.mouse_delta;
            if d != Vec2::ZERO {
                out = camera::look(&out, d.x, d.y, self.sensitivity);
            }
        } else if let Some(d) = input.middle_drag.filter(|d| *d != Vec2::ZERO) {
            out = if input.shift { camera::pan(&out, d.x, d.y, input.view_height) } else { camera::orbit(&out, d.x, d.y, self.sensitivity) };
        }
        // Wheel: speed during the flight, zoom otherwise.
        if input.wheel != 0.0 && (input.hovered || self.flying) {
            if self.flying {
                self.speed = (self.speed * SPEED_STEP.powf(input.wheel)).clamp(SPEED_RANGE.0, SPEED_RANGE.1);
            } else {
                out = camera::zoom(&out, input.wheel);
                self.last_wheel = Some(now);
            }
        }
        // Keys: movement and roll, proportional to the elapsed time. Shift goes down, except
        // during a pan (Shift + middle button).
        let descend = input.shift && keyboard && input.middle_drag.is_none() && !input.middle_down;
        let motion = Motion {
            forward: self.held(Key::W) - self.held(Key::S),
            right: self.held(Key::D) - self.held(Key::A),
            up: (self.held(Key::Space) - if descend { 1.0 } else { 0.0 }) * VERTICAL_FACTOR,
        };
        let slow = if input.ctrl { SLOW_FACTOR } else { 1.0 };
        if motion.is_zero() {
            self.moving_for = 0.0;
        } else {
            // Starts slowly for small adjustments, then reaches the speed.
            let ramp = RAMP_START + (1.0 - RAMP_START) * (self.moving_for / RAMP_TIME).min(1.0);
            self.moving_for += input.dt;
            out = camera::fly(&out, motion, self.speed * ramp * slow * input.dt);
        }
        let roll = self.held(Key::E) - self.held(Key::Q);
        if roll != 0.0 {
            out = camera::roll(&out, roll * ROLL_SPEED * slow * input.dt);
        }
        step.moved = out != *s;
        step.active = self.flying
            || descend
            || input.middle_drag.is_some()
            || !self.held.is_empty()
            || self.last_wheel.is_some_and(|t| now - t < WHEEL_BURST);
        (out, step)
    }

    fn stop_flight(&mut self) {
        self.flying = false;
        self.sticky = false;
    }

    /// Forgets the held keys and the flight (window closed).
    fn reset(&mut self) {
        self.held.clear();
        self.stop_flight();
    }
}

/// Fade towards a viewpoint.
#[derive(Debug, Clone, Copy)]
struct Fade {
    from: CameraSettings,
    to: CameraSettings,
    start: f64,
    duration: f32,
}

impl Fade {
    /// Settings at `now`, and whether the fade is over.
    fn at(&self, now: f64) -> (CameraSettings, bool) {
        let u = if self.duration > 0.0 { ((now - self.start) / f64::from(self.duration)) as f32 } else { 1.0 };
        (interpolate_settings(&self.from, &self.to, smoothstep(u.clamp(0.0, 1.0))), u >= 1.0)
    }
}

/// State of the open window.
struct State {
    opened: NodeId,
    maximized: bool,
    nav: Navigator,
    /// Duration of the fade towards a viewpoint (seconds, 0: at once).
    fade_duration: f32,
    fade: Option<Fade>,
    /// With a trajectory: the navigated view, shown through engine overrides until a key is set.
    preview: Option<CameraSettings>,
    view_name: String,
    renaming: Option<(usize, String)>,
    /// Asking to create a Camera 3D for the first key.
    confirm_create: bool,
    /// The view had the keyboard on the last frame.
    captures: bool,
    /// The cursor is grabbed by the flight.
    grabbed: bool,
    /// Rectangle of the view on the last frame.
    view_rect: Option<Rect>,
    /// Last pointer position during a flight (see [`Input::read`]).
    flight_pointer: Option<egui::Pos2>,
}

impl State {
    fn new(opened: NodeId) -> Self {
        Self {
            opened,
            maximized: false,
            nav: Navigator::default(),
            fade_duration: 1.0,
            fade: None,
            preview: None,
            view_name: String::new(),
            renaming: None,
            confirm_create: false,
            captures: false,
            grabbed: false,
            view_rect: None,
            flight_pointer: None,
        }
    }
}

/// What the window needs from the application for one frame.
pub struct Env<'a> {
    pub history: &'a mut History,
    /// Engine of the previews (errors, values of the bound parameters); `None` in tests.
    pub engine: Option<&'a Engine>,
    /// Texture of a node registered with egui.
    pub texture: &'a dyn Fn(NodeId) -> Option<TextureId>,
    pub clock: &'a mut Clock,
    /// Project time of the frame (seconds).
    pub time: f32,
}

/// The framing window (one at a time).
#[derive(Default)]
pub struct Framing {
    state: Option<State>,
    /// The window that aligns a projector on a model, next to this one.
    align: projector_align::Window,
    /// Counter of the gestures: the writes of one gesture share a history key.
    gesture: u64,
}

impl Framing {
    /// Opens the window on `node` (replaces the current one).
    pub fn open(&mut self, node: NodeId) {
        if self.state.as_ref().is_none_or(|s| s.opened != node) {
            let mut state = State::new(node);
            if let Some(old) = self.state.take() {
                state.nav.speed = old.nav.speed;
                state.nav.sensitivity = old.nav.sensitivity;
                state.fade_duration = old.fade_duration;
                state.maximized = old.maximized;
            }
            self.state = Some(state);
        }
    }

    pub fn is_open(&self) -> bool {
        self.state.is_some()
    }

    /// Node the window was opened on.
    pub fn opened(&self) -> Option<NodeId> {
        self.state.as_ref().map(|s| s.opened)
    }

    /// True while the view takes the keyboard: the shortcuts of the editor must not run.
    pub fn captures_keyboard(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.captures) || self.align.captures_keyboard()
    }

    /// Nodes to evaluate every frame while the window is open: the render node shown and the
    /// node written.
    pub fn nodes_to_evaluate(&self, graph: &Graph) -> Vec<NodeId> {
        let framed = self.state.as_ref().and_then(|s| target::resolve(graph, s.opened));
        let framed = framed.into_iter().flat_map(|t| t.render.into_iter().chain([t.write]));
        framed.chain(self.align.nodes_to_evaluate(graph)).collect::<BTreeSet<NodeId>>().into_iter().collect()
    }

    /// Parameters of the Camera 3D replaced while a navigated view previews over its
    /// trajectory: the trajectory is emptied and the parameters take the view. `None` otherwise.
    pub fn param_overrides(&self, graph: &Graph) -> Option<ParamOverrides> {
        let s = self.state.as_ref()?;
        let preview = s.preview?;
        let t = target::resolve(graph, s.opened)?;
        if !t.writes_camera(graph) {
            return None;
        }
        let mut values: BTreeMap<String, ParamValue> =
            CameraSettings::NAMES.into_iter().zip(preview.values()).map(|(n, v)| (n.to_string(), ParamValue::Float(v))).collect();
        values.insert("path".into(), ParamValue::Text(String::new()));
        Some(BTreeMap::from([(t.write, values)]))
    }

    /// The project and the screens: where the calibration measurements are, and whose they are.
    pub fn set_calibration(&mut self, project: Option<&std::path::Path>, screens: &[crate::screens::Screen]) {
        self.align.set_calibration(project, screens);
    }

    /// Draws the window and applies its changes. Returns the errors to report.
    pub fn show(&mut self, ctx: &Context, mut env: Env<'_>) -> Vec<String> {
        let mut errors = self.align.show(ctx, &mut env);
        let Some(mut state) = self.state.take() else { return errors };
        let Some(target) = target::resolve(env.history.graph(), state.opened) else {
            release_cursor(ctx, &mut state);
            return errors;
        };
        let mut open = true;
        let name = env.history.graph().node(state.opened).map(|n| n.name.clone()).unwrap_or_default();
        // Placed like every floating window: inside the work area (never over the bars), centred
        // at first, at most the size of the area; maximized, it takes the whole work area.
        let area = theme::work_area(ctx);
        let mut window = egui::Window::new(projekt_i18n::t!("framing.title", name = name))
            .id(Id::unique("framing_window"))
            .frame(theme::frame_window())
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .constrain_to(area)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(area.center())
            .min_size(theme::FRAMING_MIN_SIZE.min(area.size()))
            .default_size(theme::FRAMING_SIZE.min(area.size()));
        if state.maximized {
            window = window.fixed_rect(area);
        }
        window.show(ctx, |ui| {
            let mut frame = Frame { state: &mut state, target, env, gesture: &mut self.gesture, errors: &mut errors };
            frame.ui(ui);
        });
        if open {
            self.state = Some(state);
        } else {
            release_cursor(ctx, &mut state);
            if state.captures {
                ctx.memory_mut(|m| m.surrender_focus(view_id()));
            }
        }
        errors
    }
}

/// True where the cursor can be locked in place (Wayland); elsewhere it is confined and warped.
fn locks_cursor() -> bool {
    cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

/// Captures the cursor during the flight: hidden, and locked where the system can (Wayland),
/// otherwise brought back to the centre of the `view` every frame, so that it never stops at
/// an edge nor leaves the window. The look reads the raw motion of the mouse.
///
/// No grab under X11: a pointer grab makes the server report that the pointer left the
/// window, and egui then drops the raw motion while no button is held (the flight by click
/// did not look around). The warp alone keeps the pointer inside.
fn flight_cursor(ctx: &Context, flying: bool, view: Option<Rect>, grabbed: &mut bool) {
    let locked = locks_cursor();
    if flying != *grabbed {
        let grab = if !flying {
            CursorGrab::None
        } else if locked {
            CursorGrab::Locked
        } else if cfg!(target_os = "windows") {
            CursorGrab::Confined
        } else {
            CursorGrab::None
        };
        ctx.send_viewport_cmd(ViewportCommand::CursorGrab(grab));
        ctx.send_viewport_cmd(ViewportCommand::CursorVisible(!flying));
        *grabbed = flying;
    }
    if flying
        && !locked
        && let Some(view) = view
    {
        ctx.send_viewport_cmd(ViewportCommand::CursorPosition(view.center()));
    }
}

fn view_id() -> Id {
    Id::unique("framing_view")
}

fn release_cursor(ctx: &Context, state: &mut State) {
    state.nav.reset();
    if state.grabbed {
        ctx.send_viewport_cmd(ViewportCommand::CursorGrab(CursorGrab::None));
        ctx.send_viewport_cmd(ViewportCommand::CursorVisible(true));
        state.grabbed = false;
    }
}

/// One frame of the window.
struct Frame<'a, 'e> {
    state: &'a mut State,
    target: Target,
    env: Env<'e>,
    gesture: &'a mut u64,
    errors: &'a mut Vec<String>,
}

/// Label of a camera parameter, from the node kind.
fn param_label(kind: &str, param: &str) -> String {
    registry().get(kind).and_then(|d| d.param(param)).map_or_else(|| param.to_string(), |p| p.label.clone())
}

/// Short label of a camera parameter in the framing toolbar (the long one, with its range, is the
/// tooltip): the row stays on one or two lines.
fn short_label(param: &str) -> String {
    match param {
        "azimuth" => projekt_i18n::t!("framing.param.azimuth"),
        "elevation" => projekt_i18n::t!("framing.param.elevation"),
        "distance" => projekt_i18n::t!("framing.param.distance"),
        "fov" => projekt_i18n::t!("framing.param.fov"),
        "roll" => projekt_i18n::t!("framing.param.roll"),
        "shift_x" => projekt_i18n::t!("framing.param.shift_x"),
        "shift_y" => projekt_i18n::t!("framing.param.shift_y"),
        "target_x" => projekt_i18n::t!("framing.param.target_x"),
        "target_y" => projekt_i18n::t!("framing.param.target_y"),
        "target_z" => projekt_i18n::t!("framing.param.target_z"),
        other => other.to_string(),
    }
}

impl Frame<'_, '_> {
    fn graph(&self) -> &Graph {
        self.env.history.graph()
    }

    /// Keys of the trajectory of the written Camera 3D (empty for a render node).
    fn keys(&mut self) -> Vec<projekt_graph::camera::CameraKey> {
        if !self.target.writes_camera(self.graph()) {
            return Vec::new();
        }
        match target::read_path(self.graph(), self.target.write) {
            Ok(k) => k,
            Err(e) => {
                self.errors.push(e);
                Vec::new()
            }
        }
    }

    /// Settings currently shown: the preview, the trajectory at the project time, or the
    /// parameters (bound ones at their value of the frame).
    fn current(&self, keys: &[projekt_graph::camera::CameraKey]) -> CameraSettings {
        if !keys.is_empty() {
            return self.state.preview.or_else(|| sample_path(keys, f64::from(self.env.time))).unwrap_or_default();
        }
        let mut s = target::read_settings(self.graph(), self.target.write);
        if let Some(engine) = self.env.engine {
            let mut values = s.values();
            for (v, name) in values.iter_mut().zip(CameraSettings::NAMES) {
                if let Some(ParamValue::Float(x)) = engine.bound_value(self.target.write, name) {
                    *v = *x;
                }
            }
            s = CameraSettings::from_values(values);
        }
        s
    }

    /// Writes `s`: in the preview when a trajectory drives the camera, else in the parameters,
    /// under the key of the current gesture.
    fn commit(&mut self, s: &CameraSettings, driven: bool) {
        if driven {
            self.state.preview = Some(camera::sanitize(s));
            return;
        }
        let bound = target::bound_params(self.graph(), self.target.write);
        let Some(cmd) = target::write_command(self.graph(), self.target.write, s, &bound) else { return };
        let key = format!("framing:{}:{}", self.target.write.0, self.gesture);
        if let Err(e) = sync::apply(self.env.history, cmd, Some(&key)) {
            self.errors.push(e);
        }
    }

    /// Applies a discrete change (viewpoints, keys): its own undo step.
    fn apply(&mut self, cmd: Command) {
        *self.gesture += 1;
        if let Err(e) = sync::apply(self.env.history, cmd, None) {
            self.errors.push(e);
        }
    }

    fn set_text(&mut self, param: &str, text: String) {
        self.apply(Command::SetParam { node: self.target.write, param: param.into(), value: ParamValue::Text(text) });
    }

    fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let keys = self.keys();
        let driven = !keys.is_empty();
        if !driven {
            self.state.preview = None;
        }
        let base = self.current(&keys);
        let mut s = base;
        // A fade in progress.
        let mut fading = false;
        if let Some(f) = self.state.fade {
            let (v, done) = f.at(now);
            s = v;
            fading = !done;
            if done {
                self.state.fade = None;
            }
            ctx.request_repaint();
        }

        self.toolbar(ui, &mut s);
        self.notices(ui, driven);
        // The view on the left, the side column on the right, and under the view the reminder of
        // the controls, wrapped to its width (never over the image, never cut).
        let area = ui.available_rect_before_wrap();
        let side_width = theme::FRAMING_SIDE_WIDTH.min(area.width() / 2.0);
        let left = Rect::from_min_max(area.min, pos2(area.max.x - side_width - theme::GUTTER, area.max.y));
        let side = Rect::from_min_max(pos2(left.max.x + theme::GUTTER, area.min.y), area.max);
        let hint = ui.painter().layout(projekt_i18n::t!("framing.hint"), egui::FontId::proportional(theme::TEXT_SMALL), theme::TEXT_SOFT, left.width());
        let view = Rect::from_min_max(left.min, pos2(left.max.x, (left.max.y - hint.size().y - theme::SPACE_XS).max(left.min.y)));
        ui.painter().galley(pos2(left.min.x, view.max.y + theme::SPACE_XS), hint, theme::TEXT_SOFT);
        ui.allocate_rect(area, Sense::hover());

        // The view: image of the render node and navigation.
        let response = ui.interact(view, view_id(), Sense::click_and_drag());
        self.paint_view(ui, view);
        let gizmo_area = gizmo::rect(view);
        let mut input = Input::read(&ctx, &response, self.state.nav.flying, &mut self.state.flight_pointer);
        // Over the gizmo, the view does not start a flight: the gizmo takes the mouse.
        if !self.state.nav.flying && ctx.pointer_hover_pos().is_some_and(|p| gizmo_area.contains(p)) {
            input.left_pressed = false;
        }
        let (moved, step) = self.state.nav.step(&s, &input, now);
        if step.moved {
            s = moved;
            self.state.fade = None;
            fading = false;
        }
        let mut gizmo_active = false;
        if !self.state.nav.flying {
            let g = gizmo::show(ui, gizmo_area, &s, view.height());
            if let Some(n) = g.settings {
                s = n;
                self.state.fade = None;
                fading = false;
            }
            gizmo_active = g.active;
        }
        self.state.view_rect = Some(view);
        self.keyboard(&ctx, &response, &input);
        flight_cursor(&ctx, self.state.nav.flying, self.state.view_rect, &mut self.state.grabbed);
        if self.state.nav.flying {
            let text = projekt_i18n::t!("framing.flying", speed = format!("{:.2}", self.state.nav.speed));
            theme::paint_overlay(&ui.painter_at(view), view.left_top() + vec2(theme::SPACE_M, theme::SPACE_M), view.width() - 2.0 * theme::SPACE_M, &[(text, theme::TEXT)]);
        }
        if step.active || self.state.captures {
            ctx.request_repaint();
        }

        // Side column: viewpoints and keys.
        let mut side_ui = ui.new_child(UiBuilder::new().max_rect(side));
        egui::ScrollArea::vertical().id_salt("framing_side").show(&mut side_ui, |ui| {
            self.views(ui, &mut s, now);
            self.key_list(ui, &s, &keys);
        });

        if s != base {
            self.commit(&s, driven);
        }
        // Gesture over (no button, key, wheel burst nor fade): the next writes are a new step.
        let pointer = ctx.input(|i| i.pointer.any_down());
        if !(step.active || gizmo_active || fading || pointer) {
            *self.gesture += 1;
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, s: &mut CameraSettings) {
        let kind = self.graph().node(self.target.write).map(|n| n.kind.clone()).unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            let (icon, tip) = if self.state.maximized {
                (egui_phosphor::regular::CORNERS_IN, projekt_i18n::t!("framing.restore"))
            } else {
                (egui_phosphor::regular::CORNERS_OUT, projekt_i18n::t!("framing.maximize"))
            };
            if theme::icon_button(ui, icon, &tip).clicked() {
                self.state.maximized = !self.state.maximized;
            }
            if ui.button(format!("{} {}", egui_phosphor::regular::CROSSHAIR, projekt_i18n::t!("framing.recenter"))).on_hover_text(projekt_i18n::t!("framing.recenter_tooltip")).clicked() {
                *s = camera::recenter(s);
            }
            ui.separator();
            ui.label(projekt_i18n::t!("framing.speed")).on_hover_text(projekt_i18n::t!("framing.speed_tooltip"));
            ui.add(egui::DragValue::new(&mut self.state.nav.speed).range(SPEED_RANGE.0..=SPEED_RANGE.1).speed(0.02).max_decimals(3).suffix(" u/s"));
            ui.label(projekt_i18n::t!("framing.sensitivity")).on_hover_text(projekt_i18n::t!("framing.sensitivity_tooltip"));
            ui.add(egui::DragValue::new(&mut self.state.nav.sensitivity).range(0.01..=2.0).speed(0.005).max_decimals(3));
            ui.label(projekt_i18n::t!("framing.fade")).on_hover_text(projekt_i18n::t!("framing.fade_tooltip"));
            ui.add(egui::DragValue::new(&mut self.state.fade_duration).range(0.0..=30.0).speed(0.02).max_decimals(2).suffix(" s"));
            ui.separator();
            ui.label(RichText::new(format!("{} {}", egui_phosphor::regular::QUESTION, projekt_i18n::t!("framing.help")))).on_hover_text(projekt_i18n::t!("framing.help_text"));
        });
        ui.horizontal_wrapped(|ui| {
            let bound = target::bound_params(self.graph(), self.target.write);
            // A short label and its value, kept together when the row wraps; the long label of
            // the parameter (with its range) is in the tooltip. Every value has the same width.
            let field = |ui: &mut Ui, name: &str, v: &mut f32, speed: f64, range: (f32, f32), suffix: &str| {
                // egui does not wrap a nested row by itself: it would widen the window instead.
                let label = egui::WidgetText::from(short_label(name)).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
                if label.size().x + ui.spacing().item_spacing.x + theme::FIELD_NUMBER_WIDTH > ui.available_size_before_wrap().x {
                    ui.end_row();
                }
                ui.horizontal(|ui| {
                    let tip = format!("{}\n{}", param_label(&kind, name), projekt_i18n::t!("framing.fine_tooltip"));
                    ui.label(short_label(name)).on_hover_text(&tip);
                    let w = egui::DragValue::new(v).speed(speed).range(range.0..=range.1).min_decimals(2).max_decimals(4).suffix(suffix);
                    ui.add_enabled_ui(!bound.contains(&name), |ui| ui.add_sized([theme::FIELD_NUMBER_WIDTH, theme::CONTROL_HEIGHT], w)).inner.on_hover_text(&tip);
                });
            };
            field(ui, "azimuth", &mut s.azimuth, 0.2, (-360.0, 360.0), "°");
            field(ui, "elevation", &mut s.elevation, 0.2, (-camera::ELEVATION_LIMIT, camera::ELEVATION_LIMIT), "°");
            field(ui, "distance", &mut s.distance, 0.01, camera::DISTANCE_RANGE, "");
            field(ui, "fov", &mut s.fov, 0.1, camera::FOV_RANGE, "°");
            field(ui, "roll", &mut s.roll, 0.2, (-180.0, 180.0), "°");
            let shift = (-camera::SHIFT_LIMIT, camera::SHIFT_LIMIT);
            field(ui, "shift_x", &mut s.shift_x, 0.002, shift, "");
            field(ui, "shift_y", &mut s.shift_y, 0.002, shift, "");
            let t = (-camera::TARGET_LIMIT, camera::TARGET_LIMIT);
            field(ui, "target_x", &mut s.target_x, 0.01, t, "");
            field(ui, "target_y", &mut s.target_y, 0.01, t, "");
            field(ui, "target_z", &mut s.target_z, 0.01, t, "");
        });
    }

    fn notices(&mut self, ui: &mut Ui, driven: bool) {
        let g = self.graph();
        let written = g.node(self.target.write).map(|n| n.name.clone()).unwrap_or_default();
        ui.label(RichText::new(projekt_i18n::t!("framing.writes_to", name = written)).small().color(theme::TEXT_SOFT));
        let kind = g.node(self.target.write).map(|n| n.kind.clone()).unwrap_or_default();
        let bound = target::bound_params(g, self.target.write);
        if !bound.is_empty() {
            let names: Vec<String> = bound.iter().map(|p| param_label(&kind, p)).collect();
            ui.colored_label(theme::WARNING, projekt_i18n::t!("framing.bound_warning", params = names.join(", ")));
        }
        if self.target.foreign_camera {
            ui.colored_label(theme::WARNING, projekt_i18n::t!("framing.foreign_camera"));
        }
        if let Some(e) = self.target.render.and_then(|r| self.env.engine.and_then(|e| e.error(r))) {
            ui.colored_label(theme::ERROR_TEXT, e.to_string());
        }
        if driven {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(theme::MODULATION, projekt_i18n::t!("framing.path_drives"));
                if self.state.preview.is_some() {
                    ui.colored_label(theme::WARNING, projekt_i18n::t!("framing.path_preview"));
                    if ui.button(projekt_i18n::t!("framing.path_resume")).clicked() {
                        self.state.preview = None;
                    }
                }
            });
        }
    }

    fn paint_view(&self, ui: &Ui, view: Rect) {
        let painter = ui.painter_at(view);
        let Some(render) = self.target.render else {
            theme::paint_image_fit(&painter, view, 0.0, 0.0, None, &projekt_i18n::t!("framing.no_render"));
            return;
        };
        // The image of the render node at the aspect ratio of the project, on neutral bands.
        let [w, h] = self.graph().resolution();
        let ratio = if h > 0 { w as f32 / h as f32 } else { 0.0 };
        let rect = theme::paint_image_fit(&painter, view, 0.0, ratio, (self.env.texture)(render), &projekt_i18n::t!("framing.no_image"));
        // Centre mark: the target.
        let c = rect.center();
        let stroke = egui::Stroke::new(theme::STROKE, Color32::from_white_alpha(90));
        painter.line_segment([c - vec2(theme::SPACE_S, 0.0), c + vec2(theme::SPACE_S, 0.0)], stroke);
        painter.line_segment([c - vec2(0.0, theme::SPACE_S), c + vec2(0.0, theme::SPACE_S)], stroke);
    }

    /// The view takes the keyboard while the pointer is over it or during a gesture, and gives
    /// it back afterwards.
    fn keyboard(&mut self, ctx: &Context, response: &egui::Response, input: &Input) {
        // A text field being typed in keeps the keyboard, unless the flight takes it.
        let hovered = input.hovered && !input.typing;
        let wants = self.state.nav.wants_keyboard(hovered) || response.dragged();
        let id = response.id;
        if wants {
            ctx.memory_mut(|m| {
                m.request_focus(id);
                m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false });
            });
        } else if self.state.captures || response.has_focus() {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        self.state.captures = wants;
    }

    fn views(&mut self, ui: &mut Ui, s: &mut CameraSettings, now: f64) {
        theme::window_section(ui, &projekt_i18n::t!("framing.views"), true);
        let mut views = match target::read_views(self.graph(), self.target.write) {
            Ok(v) => v,
            Err(e) => {
                ui.colored_label(theme::ERROR_TEXT, e);
                return;
            }
        };
        theme::row_from_right(ui, |ui| {
            let save = ui.button(projekt_i18n::t!("framing.view_save"));
            ui.add(egui::TextEdit::singleline(&mut self.state.view_name).hint_text(projekt_i18n::t!("framing.view_name")).desired_width(ui.available_width()));
            if save.clicked() {
                let mut name = self.state.view_name.trim().to_string();
                if name.is_empty() {
                    name = projekt_i18n::t!("framing.view_default_name", n = views.len() + 1);
                }
                if add_view(&mut views, &name, camera::sanitize(s)).is_some() {
                    self.set_text("views", write_views(&views));
                    self.state.view_name.clear();
                }
            }
        });
        if views.is_empty() {
            theme::window_note(ui, &projekt_i18n::t!("framing.views_empty"));
            return;
        }
        let mut change: Option<Vec<projekt_graph::camera::CameraView>> = None;
        for i in 0..views.len() {
            ui.horizontal(|ui| {
                let renaming = self.state.renaming.as_ref().filter(|(at, _)| *at == i).map(|(_, t)| t.clone());
                if let Some(mut text) = renaming {
                    let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(ui.available_width()));
                    if r.lost_focus() {
                        let mut copy = views.clone();
                        if ui.input(|i| i.key_pressed(Key::Enter)) && rename_view(&mut copy, i, &text) {
                            change = Some(copy);
                        }
                        self.state.renaming = None;
                    } else {
                        if !r.has_focus() {
                            r.request_focus();
                        }
                        self.state.renaming = Some((i, text));
                    }
                    return;
                }
                if ui.button(&views[i].name).on_hover_text(projekt_i18n::t!("framing.view_go")).clicked() {
                    let to = views[i].settings;
                    if self.state.fade_duration > 0.0 {
                        self.state.fade = Some(Fade { from: *s, to, start: now, duration: self.state.fade_duration });
                    } else {
                        *s = to;
                    }
                }
                if theme::icon_button(ui, egui_phosphor::regular::PENCIL_SIMPLE, &projekt_i18n::t!("framing.view_rename")).clicked() {
                    self.state.renaming = Some((i, views[i].name.clone()));
                }
                if theme::icon_button(ui, egui_phosphor::regular::TRASH, &projekt_i18n::t!("framing.view_delete")).clicked() {
                    let mut copy = views.clone();
                    remove_view(&mut copy, i);
                    change = Some(copy);
                }
            });
        }
        if let Some(v) = change {
            views = v;
            self.set_text("views", write_views(&views));
        }
    }

    fn key_list(&mut self, ui: &mut Ui, s: &CameraSettings, keys: &[projekt_graph::camera::CameraKey]) {
        theme::window_section(ui, &projekt_i18n::t!("framing.keys"), false);
        let time = f64::from(self.env.time);
        let time_text = format!("{time:.2}");
        let add = ui
            .button(format!("{} {}", egui_phosphor::regular::DIAMOND, projekt_i18n::t!("framing.key_add")))
            .on_hover_text(projekt_i18n::t!("framing.key_add_tooltip", time = time_text));
        let camera_node = self.target.writes_camera(self.graph());
        if add.clicked() {
            if camera_node {
                let mut k = keys.to_vec();
                set_key(&mut k, time, camera::sanitize(s), CameraInterpolation::Linear);
                self.set_text("path", write_path(&k));
                self.state.preview = None;
            } else {
                self.state.confirm_create = true;
            }
        }
        if self.state.confirm_create && !camera_node {
            ui.colored_label(theme::WARNING, projekt_i18n::t!("framing.create_camera"));
            ui.horizontal(|ui| {
                if ui.button(projekt_i18n::t!("framing.create_camera_confirm")).clicked() {
                    self.state.confirm_create = false;
                    let mut k = Vec::new();
                    set_key(&mut k, time, camera::sanitize(s), CameraInterpolation::Linear);
                    let cmd = self.target.render.and_then(|r| target::create_camera_command(self.graph(), r, s, &write_path(&k)));
                    if let Some(cmd) = cmd {
                        self.apply(cmd);
                    }
                }
                if ui.button(projekt_i18n::t!("framing.cancel")).clicked() {
                    self.state.confirm_create = false;
                }
            });
        }
        if keys.is_empty() {
            theme::window_note(ui, &projekt_i18n::t!("framing.keys_empty"));
            return;
        }
        let mut remove = None;
        for (i, k) in keys.iter().enumerate() {
            ui.horizontal(|ui| {
                let here = (k.t - time).abs() <= projekt_graph::camera::KEY_TIME_TOLERANCE;
                let label = projekt_i18n::t!("framing.key_time", time = format!("{:.2}", k.t));
                if ui.selectable_label(here, label).on_hover_text(projekt_i18n::t!("framing.key_go")).clicked() {
                    let paused = self.env.clock.paused();
                    if let Some(c) = clock_at(k.t, paused, Instant::now()) {
                        *self.env.clock = c;
                    }
                    self.state.preview = None;
                }
                if theme::icon_button(ui, egui_phosphor::regular::TRASH, &projekt_i18n::t!("framing.key_delete")).clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            let mut k = keys.to_vec();
            remove_key(&mut k, i);
            self.set_text("path", write_path(&k));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Modifiers, RawInput};
    use projekt_graph::camera::parse_views;

    fn add(h: &mut History, kind: &str) -> NodeId {
        let id = h.graph().next_node_id();
        h.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }).unwrap();
        id
    }

    fn key(k: Key, pressed: bool) -> (Key, bool, bool) {
        (k, pressed, false)
    }

    #[test]
    fn flight_is_proportional_to_the_elapsed_time() {
        let s = CameraSettings::default();
        let run = |frames: usize, dt: f32| {
            let mut nav = Navigator::default();
            let mut s = s;
            for i in 0..frames {
                let keys = if i == 0 { vec![key(Key::W, true)] } else { vec![] };
                let input = Input { dt, hovered: true, keys, ..Default::default() };
                s = nav.step(&s, &input, i as f64 * f64::from(dt)).0;
            }
            s
        };
        let a = run(100, 0.01);
        let b = run(1000, 0.001);
        let moved = |x: &CameraSettings| camera::position(x)[2] - camera::position(&s)[2];
        assert!((moved(&a) - moved(&b)).abs() < 2e-3, "{} / {}", moved(&a), moved(&b));
        // One second at speed 0.5 with the ramp: 0.5 * (0.25 + 0.75 * (0.5 / 1.5)) = 0.25.
        let p = camera::position(&s);
        let q = camera::position(&b);
        let d = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)).sqrt();
        assert!((d - 0.25).abs() < 2e-3, "{d}");
        assert!((b.distance - s.distance).abs() < 1e-6);
    }

    #[test]
    fn keys_are_ignored_away_from_the_view_and_released_on_key_up() {
        let mut nav = Navigator::default();
        let s = CameraSettings::default();
        let away = Input { dt: 0.1, keys: vec![key(Key::W, true)], ..Default::default() };
        let (out, step) = nav.step(&s, &away, 0.0);
        assert_eq!(out, s);
        assert!(!step.active);
        let on = Input { dt: 0.1, hovered: true, keys: vec![key(Key::D, true)], ..Default::default() };
        let (_, step) = nav.step(&s, &on, 0.1);
        assert!(step.moved && step.active);
        let up = Input { dt: 0.1, hovered: true, keys: vec![key(Key::D, false)], ..Default::default() };
        let (out, step) = nav.step(&s, &up, 0.2);
        assert_eq!(out, s);
        assert!(!step.active);
    }

    #[test]
    fn the_wheel_sets_the_speed_in_flight_and_zooms_otherwise() {
        let mut nav = Navigator::default();
        let s = CameraSettings::default();
        let zoom = Input { hovered: true, wheel: 1.0, ..Default::default() };
        let (out, step) = nav.step(&s, &zoom, 0.0);
        assert!((out.distance - s.distance / 1.2).abs() < 1e-4);
        assert!(step.active, "a wheel burst is a gesture");
        assert!(!nav.step(&out, &Input { hovered: true, ..Default::default() }, 1.0).1.active);
        let fly = Input { hovered: true, left_down: true, left_pressed: true, wheel: 2.0, ..Default::default() };
        let (out, _) = nav.step(&s, &fly, 2.0);
        assert!(nav.flying);
        assert_eq!(out.distance, s.distance);
        assert!((nav.speed - 0.5 * SPEED_STEP * SPEED_STEP).abs() < 1e-4);
    }

    #[test]
    fn left_button_looks_and_middle_button_orbits_or_pans() {
        let s = CameraSettings::default();
        let mut nav = Navigator::default();
        let look = Input { hovered: true, left_down: true, left_pressed: true, mouse_delta: vec2(20.0, 0.0), ..Default::default() };
        let (out, _) = nav.step(&s, &look, 0.0);
        assert!((camera::position(&out)[0] - camera::position(&s)[0]).abs() < 1e-4, "the camera stays in place");
        assert!(out.azimuth < s.azimuth);
        let mut nav = Navigator::default();
        let orbit = Input { hovered: true, middle_drag: Some(vec2(20.0, 0.0)), view_height: 400.0, ..Default::default() };
        let (out, _) = nav.step(&s, &orbit, 0.0);
        assert_eq!(camera::target(&out), camera::target(&s));
        let pan = Input { shift: true, ..orbit };
        let (out, _) = nav.step(&s, &pan, 0.0);
        assert_ne!(camera::target(&out), camera::target(&s));
        assert_eq!(out.azimuth, s.azimuth);
        // Shift with the middle button pans, it does not go down.
        assert!((out.target_y - s.target_y).abs() < 1e-6);
    }

    #[test]
    fn a_left_click_keeps_the_flight_until_escape_or_a_right_click() {
        let s = CameraSettings::default();
        let mut nav = Navigator::default();
        // Press and release within the click time: the flight stays on, the mouse looks.
        nav.step(&s, &Input { hovered: true, left_down: true, left_pressed: true, ..Default::default() }, 0.0);
        nav.step(&s, &Input { hovered: true, left_released: true, ..Default::default() }, 0.1);
        assert!(nav.flying);
        let (out, step) = nav.step(&s, &Input { hovered: true, mouse_delta: vec2(30.0, 0.0), ..Default::default() }, 0.2);
        assert!(out.azimuth != s.azimuth && step.active);
        // Escape ends it, and so do a left click and a new right click.
        nav.step(&s, &Input { hovered: true, keys: vec![key(Key::Escape, true)], ..Default::default() }, 0.3);
        assert!(!nav.flying);
        nav.step(&s, &Input { hovered: true, left_down: true, left_pressed: true, left_released: true, ..Default::default() }, 1.0);
        assert!(nav.flying, "a click in a single frame also keeps the flight");
        nav.step(&s, &Input { hovered: true, right_pressed: true, ..Default::default() }, 1.5);
        assert!(!nav.flying, "a right click ends it");
        // A long press flies while held only.
        nav.step(&s, &Input { hovered: true, left_down: true, left_pressed: true, ..Default::default() }, 2.0);
        nav.step(&s, &Input { hovered: true, left_down: true, ..Default::default() }, 2.5);
        assert!(nav.flying);
        nav.step(&s, &Input { hovered: true, left_released: true, ..Default::default() }, 3.0);
        assert!(!nav.flying);
    }

    #[test]
    fn the_flight_starts_slowly_and_goes_up_at_half_speed() {
        let s = CameraSettings::default();
        let mut nav = Navigator::default();
        let first = nav.step(&s, &Input { dt: 0.1, hovered: true, keys: vec![key(Key::Space, true)], ..Default::default() }, 0.0).0;
        let climb = first.target_y - s.target_y;
        assert!((climb - 0.5 * RAMP_START * VERTICAL_FACTOR * 0.1).abs() < 1e-5, "{climb}");
        let mut last = first;
        for i in 1..30 {
            last = nav.step(&last, &Input { dt: 0.1, hovered: true, ..Default::default() }, f64::from(i) * 0.1).0;
        }
        let next = nav.step(&last, &Input { dt: 0.1, hovered: true, ..Default::default() }, 3.0).0;
        assert!((next.target_y - last.target_y - 0.5 * VERTICAL_FACTOR * 0.1).abs() < 1e-5, "full speed after the ramp");
    }

    #[test]
    fn roll_keys_and_slow_mode() {
        let s = CameraSettings::default();
        let mut nav = Navigator::default();
        let (out, _) = nav.step(&s, &Input { dt: 0.5, hovered: true, keys: vec![key(Key::E, true)], ..Default::default() }, 0.0);
        assert!((out.roll - ROLL_SPEED * 0.5).abs() < 1e-3);
        let (slow, _) = nav.step(&out, &Input { dt: 0.5, hovered: true, ctrl: true, ..Default::default() }, 0.5);
        assert!((slow.roll - out.roll - ROLL_SPEED * 0.5 * SLOW_FACTOR).abs() < 1e-3);
    }

    #[test]
    fn the_clock_can_be_set_to_a_key() {
        let now = Instant::now() + Duration::from_secs(100);
        let c = clock_at(2.5, true, now).unwrap();
        assert!((c.time(now) - 2.5).abs() < 1e-3);
        assert!(c.paused());
        let c = clock_at(1.0, false, now).unwrap();
        assert!(!c.paused() && (c.time(now + Duration::from_secs(1)) - 2.0).abs() < 1e-3);
    }

    #[test]
    fn overrides_only_while_a_trajectory_is_previewed() {
        let mut h = History::new(Graph::new());
        let c = add(&mut h, target::CAMERA_KIND);
        let mut f = Framing::default();
        f.open(c);
        assert!(f.param_overrides(h.graph()).is_none());
        f.state.as_mut().unwrap().preview = Some(CameraSettings { azimuth: 33.0, ..Default::default() });
        let o = f.param_overrides(h.graph()).unwrap();
        assert_eq!(o[&c]["azimuth"], ParamValue::Float(33.0));
        assert_eq!(o[&c]["path"], ParamValue::Text(String::new()));
        assert_eq!(f.nodes_to_evaluate(h.graph()), vec![c]);
    }

    /// Runs the window on a headless egui context.
    struct Bench {
        ctx: Context,
        time: f64,
        clock: Clock,
        /// Viewport commands sent during the last frame.
        commands: Vec<ViewportCommand>,
    }

    impl Bench {
        fn new() -> Self {
            Self { ctx: Context::default(), time: 0.0, clock: Clock::new(Instant::now()), commands: Vec::new() }
        }

        fn frame(&mut self, f: &mut Framing, h: &mut History, events: Vec<Event>) -> Vec<String> {
            self.time += 1.0 / 60.0;
            let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1400.0, 900.0));
            let input = RawInput { screen_rect: Some(screen), time: Some(self.time), events, ..Default::default() };
            let mut errors = Vec::new();
            let mut output = self.ctx.run_ui(input, |ui| {
                let texture = |_: NodeId| None;
                let env = Env { history: &mut *h, engine: None, texture: &texture, clock: &mut self.clock, time: 0.0 };
                errors = f.show(ui.ctx(), env);
            });
            output.textures_delta.clear();
            self.commands = output.viewport_output.values().flat_map(|v| v.commands.clone()).collect();
            errors
        }
    }

    fn physical(k: Key, pressed: bool) -> Event {
        // A logical key of an AZERTY keyboard: only the physical one counts.
        let logical = if k == Key::W { Key::Z } else { k };
        Event::Key { key: logical, physical_key: Some(k), pressed, repeat: false, modifiers: Modifiers::NONE }
    }

    #[test]
    fn a_left_click_in_the_view_captures_the_cursor() {
        let mut h = History::new(Graph::new());
        let r = add(&mut h, "texture.render3d");
        let mut f = Framing::default();
        f.open(r);
        let mut b = Bench::new();
        b.frame(&mut f, &mut h, vec![]);
        b.frame(&mut f, &mut h, vec![]);
        let view = f.state.as_ref().unwrap().view_rect.unwrap();
        let at = view.center();
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        b.frame(&mut f, &mut h, vec![Event::PointerMoved(at)]);
        b.frame(&mut f, &mut h, vec![button(true)]);
        assert!(b.commands.contains(&ViewportCommand::CursorVisible(false)), "{:?}", b.commands);
        b.frame(&mut f, &mut h, vec![button(false)]);
        b.frame(&mut f, &mut h, vec![]);
        let azimuth = target::read_settings(h.graph(), r).azimuth;
        // No button held: the raw motion of the mouse turns the view.
        b.frame(&mut f, &mut h, vec![Event::MouseMoved(vec2(40.0, 0.0))]);
        let turned = target::read_settings(h.graph(), r).azimuth;
        assert!(turned != azimuth, "the raw motion looks around");
        // Without raw motion, the pointer moves do, even when the warp back to the centre
        // lands in the same frame.
        b.frame(&mut f, &mut h, vec![Event::PointerMoved(at)]);
        let before = target::read_settings(h.graph(), r).azimuth;
        b.frame(&mut f, &mut h, vec![Event::PointerMoved(at + vec2(30.0, 0.0)), Event::PointerMoved(at)]);
        let after = target::read_settings(h.graph(), r).azimuth;
        assert!(after != before, "the warped pointer looks around");
        // The warp alone moves nothing.
        b.frame(&mut f, &mut h, vec![Event::PointerMoved(at + vec2(0.5, 0.5))]);
        assert_eq!(target::read_settings(h.graph(), r).azimuth, after);
        let st = f.state.as_ref().unwrap();
        assert!(st.nav.flying && st.grabbed, "a click keeps the flight");
        assert!(b.commands.iter().any(|c| matches!(c, ViewportCommand::CursorPosition(p) if *p == at)), "{:?}", b.commands);
        // Escape ends it and shows the cursor again.
        b.frame(&mut f, &mut h, vec![physical(Key::Escape, true)]);
        assert!(!f.state.as_ref().unwrap().nav.flying);
        assert!(b.commands.contains(&ViewportCommand::CursorVisible(true)), "{:?}", b.commands);
    }

    #[test]
    fn the_window_opens_flies_and_a_gesture_is_one_undo_step() {
        let mut h = History::new(Graph::new());
        let c = add(&mut h, target::CAMERA_KIND);
        let r = add(&mut h, "texture.render3d");
        h.apply(Command::Connect { from: (c, "output".into()), to: (r, "camera".into()) }).unwrap();
        let before = target::read_settings(h.graph(), c);
        let render_before = target::read_settings(h.graph(), r);
        let mut f = Framing::default();
        f.open(r);
        let mut b = Bench::new();
        assert!(b.frame(&mut f, &mut h, vec![]).is_empty());
        assert!(b.frame(&mut f, &mut h, vec![]).is_empty());
        assert!(f.is_open());
        let view = f.state.as_ref().unwrap().view_rect.expect("the view is drawn");
        assert!(view.width() > 100.0 && view.height() > 100.0, "{view:?}");
        // Pointer over the view, W held for a few frames (Z on AZERTY), then released.
        b.frame(&mut f, &mut h, vec![Event::PointerMoved(view.center())]);
        assert!(f.captures_keyboard());
        b.frame(&mut f, &mut h, vec![physical(Key::W, true)]);
        for _ in 0..5 {
            b.frame(&mut f, &mut h, vec![]);
        }
        b.frame(&mut f, &mut h, vec![physical(Key::W, false)]);
        b.frame(&mut f, &mut h, vec![]);
        let after = target::read_settings(h.graph(), c);
        assert_ne!(camera::target(&after), camera::target(&before), "the Camera 3D was written");
        assert_eq!(target::read_settings(h.graph(), r), render_before, "the render node is untouched");
        // A single undo brings everything back.
        h.undo().unwrap();
        assert_eq!(target::read_settings(h.graph(), c), before);
        // The pointer leaves the view: the keyboard is given back.
        b.frame(&mut f, &mut h, vec![Event::PointerMoved(pos2(view.max.x + 400.0, 5.0))]);
        b.frame(&mut f, &mut h, vec![]);
        assert!(!f.captures_keyboard());
    }

    #[test]
    fn a_middle_drag_orbits_as_one_undo_step() {
        let mut h = History::new(Graph::new());
        let r = add(&mut h, "texture.lidar");
        let before = target::read_settings(h.graph(), r);
        let mut f = Framing::default();
        f.open(r);
        let mut b = Bench::new();
        b.frame(&mut f, &mut h, vec![]);
        b.frame(&mut f, &mut h, vec![]);
        let view = f.state.as_ref().unwrap().view_rect.unwrap();
        let p = view.center();
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Middle, pressed, modifiers: Modifiers::NONE };
        b.frame(&mut f, &mut h, vec![Event::PointerMoved(p)]);
        b.frame(&mut f, &mut h, vec![button(p, true)]);
        for k in 1..6 {
            b.frame(&mut f, &mut h, vec![Event::PointerMoved(p + vec2(10.0 * k as f32, 0.0))]);
        }
        b.frame(&mut f, &mut h, vec![button(p + vec2(50.0, 0.0), false)]);
        b.frame(&mut f, &mut h, vec![]);
        let after = target::read_settings(h.graph(), r);
        assert!(after.azimuth < before.azimuth, "{} -> {}", before.azimuth, after.azimuth);
        h.undo().unwrap();
        assert_eq!(target::read_settings(h.graph(), r), before);
    }

    #[test]
    fn saving_a_view_writes_the_views_parameter() {
        let mut h = History::new(Graph::new());
        let r = add(&mut h, "texture.relief3d");
        let mut f = Framing::default();
        f.open(r);
        let mut b = Bench::new();
        b.frame(&mut f, &mut h, vec![]);
        // Directly through the frame logic: add a view the way the button does.
        let mut views = target::read_views(h.graph(), r).unwrap();
        add_view(&mut views, "Face", target::read_settings(h.graph(), r));
        h.apply(Command::SetParam { node: r, param: "views".into(), value: ParamValue::Text(write_views(&views)) }).unwrap();
        b.frame(&mut f, &mut h, vec![]);
        let text = match h.graph().node(r).unwrap().params.get("views") {
            Some(ParamValue::Text(t)) => t.clone(),
            _ => String::new(),
        };
        assert_eq!(parse_views(&text).unwrap()[0].name, "Face");
    }
}
