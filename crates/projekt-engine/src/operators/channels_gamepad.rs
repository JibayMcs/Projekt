//! `channels.gamepad`: a game controller as channels (gilrs: evdev on Linux, XInput on Windows).
//!
//! The channels are always the same, in this order (see [`NAMES`]), at 0 without controller:
//! `connected`, the sticks `left_x`, `left_y`, `right_x`, `right_y` (-1..1, right and up are
//! positive), the triggers `left_trigger`, `right_trigger` (0..1) and the buttons (0 or 1),
//! named after the Xbox layout (`button_a` is the bottom one).
//!
//! One thread, shared by all the nodes and stopped with the last one, reads the controllers;
//! the render thread only copies their state with `try_lock`. Plugging and unplugging is
//! followed while running.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use gilrs::{Axis, Button, Gamepad, Gilrs};

use crate::{Context, OpResult, Operator, operator};

/// Longest wait for an event: how late the stop request is noticed.
const POLL: Duration = Duration::from_millis(20);

const STICKS: [(&str, Axis); 4] =
    [("left_x", Axis::LeftStickX), ("left_y", Axis::LeftStickY), ("right_x", Axis::RightStickX), ("right_y", Axis::RightStickY)];

const TRIGGERS: [(&str, Button, Axis); 2] =
    [("left_trigger", Button::LeftTrigger2, Axis::LeftZ), ("right_trigger", Button::RightTrigger2, Axis::RightZ)];

const BUTTONS: [(&str, Button); 15] = [
    ("button_a", Button::South),
    ("button_b", Button::East),
    ("button_x", Button::West),
    ("button_y", Button::North),
    ("button_lb", Button::LeftTrigger),
    ("button_rb", Button::RightTrigger),
    ("button_back", Button::Select),
    ("button_start", Button::Start),
    ("button_guide", Button::Mode),
    ("button_left_stick", Button::LeftThumb),
    ("button_right_stick", Button::RightThumb),
    ("dpad_up", Button::DPadUp),
    ("dpad_down", Button::DPadDown),
    ("dpad_left", Button::DPadLeft),
    ("dpad_right", Button::DPadRight),
];

/// Number of values read from a controller (everything but `connected`).
const VALUES: usize = STICKS.len() + TRIGGERS.len() + BUTTONS.len();

/// Names of the channels, in the order they are published.
pub fn names() -> impl Iterator<Item = &'static str> {
    std::iter::once("connected")
        .chain(STICKS.iter().map(|s| s.0))
        .chain(TRIGGERS.iter().map(|t| t.0))
        .chain(BUTTONS.iter().map(|b| b.0))
}

/// A connected controller as read by the thread: sticks, triggers then buttons.
#[derive(Debug, Clone, PartialEq)]
pub struct Pad {
    pub name: String,
    pub values: [f32; VALUES],
}

#[derive(Debug, Clone, Default)]
struct Snapshot {
    pads: Vec<Pad>,
    error: Option<String>,
}

/// Stick value with the dead zone removed and the rest of the travel rescaled to the full range.
pub fn apply_deadzone(value: f32, deadzone: f32) -> f32 {
    let deadzone = deadzone.clamp(0.0, 0.95);
    let travel = (value.abs() - deadzone).max(0.0) / (1.0 - deadzone);
    travel.min(1.0).copysign(value)
}

/// Index of the controller asked for: the `number`th (from 1) of those whose name contains
/// `wanted` (any name if empty), without regard to case.
pub fn pick<'a>(names: impl Iterator<Item = &'a str>, wanted: &str, number: usize) -> Option<usize> {
    let wanted = wanted.trim().to_lowercase();
    names
        .enumerate()
        .filter(|(_, name)| name.to_lowercase().contains(&wanted))
        .nth(number.max(1) - 1)
        .map(|(i, _)| i)
}

/// Channels of a controller (all zeros without one).
pub fn channels(pad: Option<&Pad>, deadzone: f32) -> Vec<(String, f32)> {
    let mut values = vec![if pad.is_some() { 1.0 } else { 0.0 }];
    let read = pad.map_or([0.0; VALUES], |p| p.values);
    values.extend(read.iter().enumerate().map(|(i, v)| if i < STICKS.len() { apply_deadzone(*v, deadzone) } else { *v }));
    names().map(str::to_string).zip(values).collect()
}

fn read(gamepad: &Gamepad<'_>) -> Pad {
    let mut values = [0.0; VALUES];
    let sticks = STICKS.iter().map(|(_, axis)| gamepad.value(*axis));
    // A trigger is an analog button with the mapping of the controller, else an axis.
    let triggers = TRIGGERS.iter().map(|(_, button, axis)| {
        gamepad.button_data(*button).map_or_else(|| gamepad.value(*axis), |d| d.value()).clamp(0.0, 1.0)
    });
    let buttons = BUTTONS.iter().map(|(_, button)| if gamepad.is_pressed(*button) { 1.0 } else { 0.0 });
    for (slot, value) in values.iter_mut().zip(sticks.chain(triggers).chain(buttons)) {
        *slot = value;
    }
    Pad { name: gamepad.name().to_string(), values }
}

/// The reading thread.
struct Hub {
    snapshot: Arc<Mutex<Snapshot>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Hub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn poll_gamepads(snapshot: &Mutex<Snapshot>, stop: &AtomicBool) {
    // Created here: on Linux it is not meant to move between threads, and opening is slow.
    let mut gilrs = match Gilrs::new() {
        Ok(gilrs) => gilrs,
        Err(e) => {
            if let Ok(mut s) = snapshot.lock() {
                s.error = Some(projekt_i18n::t!("node.channels.gamepad.error.init", e = e));
            }
            return;
        }
    };
    while !stop.load(Ordering::Relaxed) {
        if gilrs.next_event_blocking(Some(POLL)).is_some() {
            while gilrs.next_event().is_some() {}
        }
        let pads: Vec<Pad> = gilrs.gamepads().map(|(_, gamepad)| read(&gamepad)).collect();
        if let Ok(mut s) = snapshot.lock() {
            s.pads = pads;
        }
    }
}

/// The running hub, started if there is none.
fn hub() -> Result<Arc<Hub>, String> {
    static HUB: Mutex<Weak<Hub>> = Mutex::new(Weak::new());
    let mut current = HUB.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(hub) = current.upgrade() {
        return Ok(hub);
    }
    let hub = Arc::new(Hub { snapshot: Arc::default(), stop: Arc::default() });
    let (snapshot, stop) = (hub.snapshot.clone(), hub.stop.clone());
    std::thread::Builder::new()
        .name("projekt-gamepad".into())
        .spawn(move || poll_gamepads(&snapshot, &stop))
        .map_err(|e| projekt_i18n::t!("node.channels.gamepad.error.init", e = e))?;
    *current = Arc::downgrade(&hub);
    Ok(hub)
}

#[derive(Default)]
struct GamepadIn {
    hub: Option<Arc<Hub>>,
    /// Last state read, kept when the thread holds the lock.
    last: Snapshot,
    published: Option<Vec<(String, f32)>>,
    chosen: Option<String>,
}

impl Operator for GamepadIn {
    fn time_dependent(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        if self.hub.is_none() {
            self.hub = Some(hub()?);
        }
        if let Some(snapshot) = self.hub.as_ref().and_then(|h| h.snapshot.try_lock().ok()) {
            self.last = snapshot.clone();
        }
        let wanted = ctx.params.text("device");
        let number = ctx.params.int("number").max(1) as usize;
        let pad = pick(self.last.pads.iter().map(|p| p.name.as_str()), &wanted, number).map(|i| &self.last.pads[i]);
        self.chosen = pad.map(|p| p.name.clone());
        let channels = channels(pad, ctx.params.float("deadzone"));
        if let Some(error) = &self.last.error {
            // The channels are published once, so that the downstream nodes find their names.
            if self.published.is_some() {
                return Err(error.clone());
            }
        }
        if self.published.as_ref() == Some(&channels) {
            return Ok(OpResult::Unchanged);
        }
        self.published = Some(channels.clone());
        Ok(OpResult::Channels(channels))
    }

    fn info(&self) -> Option<String> {
        let first = match &self.chosen {
            Some(name) => projekt_i18n::t!("node.channels.gamepad.info.connected", name = name),
            None => projekt_i18n::t!("node.channels.gamepad.info.unavailable"),
        };
        if self.last.pads.is_empty() {
            return Some(first);
        }
        let list = self.last.pads.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", ");
        Some(format!("{first}\n{}", projekt_i18n::t!("node.channels.gamepad.info.devices", list = list)))
    }
}

operator!("channels.gamepad", GamepadIn);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History};

    fn value(channels: &[(String, f32)], name: &str) -> f32 {
        channels.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("{name}")).1
    }

    #[test]
    fn deadzone_keeps_the_full_travel() {
        assert_eq!(apply_deadzone(0.05, 0.1), 0.0);
        assert_eq!(apply_deadzone(-0.05, 0.1), 0.0);
        assert_eq!(apply_deadzone(1.0, 0.1), 1.0);
        assert_eq!(apply_deadzone(-1.0, 0.1), -1.0);
        assert!((apply_deadzone(0.55, 0.1) - 0.5).abs() < 1e-6);
        assert_eq!(apply_deadzone(0.3, 0.0), 0.3);
    }

    #[test]
    fn the_channel_names_do_not_depend_on_the_controller() {
        let mut pad = Pad { name: "Pad".into(), values: [0.0; VALUES] };
        pad.values[0] = -1.0;
        pad.values[4] = 0.05;
        pad.values[6] = 1.0;
        let with = channels(Some(&pad), 0.1);
        let without = channels(None, 0.1);
        let names = |c: &[(String, f32)]| c.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
        assert_eq!(names(&with), names(&without));
        assert_eq!(with.len(), VALUES + 1);
        assert_eq!((value(&with, "connected"), value(&without, "connected")), (1.0, 0.0));
        assert_eq!(value(&with, "left_x"), -1.0);
        // The dead zone only concerns the sticks.
        assert_eq!(value(&with, "left_trigger"), 0.05);
        assert_eq!(value(&with, "button_a"), 1.0);
        assert!(without.iter().all(|(_, v)| *v == 0.0));
    }

    #[test]
    fn choice_by_name_and_number() {
        let names = ["Xbox Controller", "PS4 Controller", "Xbox Controller"];
        let pick = |wanted, number| super::pick(names.into_iter(), wanted, number);
        assert_eq!(pick("", 1), Some(0));
        assert_eq!(pick("", 2), Some(1));
        assert_eq!(pick("ps4", 1), Some(1));
        assert_eq!(pick("Xbox", 2), Some(2));
        assert_eq!(pick("Xbox", 3), None);
        assert_eq!(pick("wheel", 1), None);
    }

    #[test]
    fn the_node_publishes_its_channels_with_or_without_controller() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.gamepad");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.channels(n).len(), names().count());
    }
}
