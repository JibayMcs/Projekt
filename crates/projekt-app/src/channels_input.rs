//! Keyboard and mouse state for the `channels.keyboard` and `channels.mouse` nodes.
//!
//! egui reports the input of each viewport separately: the editor (main window) and the output
//! windows. This collector keeps what each one saw, and hands one [`InputFrame`] per evaluation
//! to the engine. Keys count only where the user is working: the editor when its window has the
//! focus and no text field is being typed in, an output window when it has the focus.

use egui::{Event, InputState, Key, PointerButton, Pos2, Rect};
use projekt_engine::InputFrame;

/// Letters, in the order of their names (`a` to `z`).
const LETTERS: [Key; 26] = [
    Key::A, Key::B, Key::C, Key::D, Key::E, Key::F, Key::G, Key::H, Key::I, Key::J, Key::K, Key::L, Key::M,
    Key::N, Key::O, Key::P, Key::Q, Key::R, Key::S, Key::T, Key::U, Key::V, Key::W, Key::X, Key::Y, Key::Z,
];
const DIGITS: [Key; 10] = [
    Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9,
];
const FUNCTIONS: [Key; 12] = [
    Key::F1, Key::F2, Key::F3, Key::F4, Key::F5, Key::F6, Key::F7, Key::F8, Key::F9, Key::F10, Key::F11, Key::F12,
];

/// Name of a key as written in the `keys` parameter of `channels.keyboard` (lowercase):
/// `a`...`z`, `0`...`9`, `f1`...`f12`, `space`, `enter`, `escape`, `tab`, `backspace`,
/// `up`, `down`, `left`, `right`. `None` for the other keys.
pub fn key_name(key: Key) -> Option<String> {
    if let Some(i) = LETTERS.iter().position(|k| *k == key) {
        return Some(char::from(b'a' + i as u8).to_string());
    }
    if let Some(i) = DIGITS.iter().position(|k| *k == key) {
        return Some(i.to_string());
    }
    if let Some(i) = FUNCTIONS.iter().position(|k| *k == key) {
        return Some(format!("f{}", i + 1));
    }
    let name = match key {
        Key::Space => "space",
        Key::Enter => "enter",
        Key::Escape => "escape",
        Key::Tab => "tab",
        Key::Backspace => "backspace",
        Key::ArrowUp => "up",
        Key::ArrowDown => "down",
        Key::ArrowLeft => "left",
        Key::ArrowRight => "right",
        _ => return None,
    };
    Some(name.to_string())
}

/// Position of `pointer` in `area`, normalised to 0..1 with the origin at the top left.
pub fn normalise(pointer: Pos2, area: Rect) -> [f32; 2] {
    let width = area.width().max(1.0);
    let height = area.height().max(1.0);
    [(pointer.x - area.min.x) / width, (pointer.y - area.min.y) / height]
}

/// Keyboard and mouse state gathered from egui, one [`InputFrame`] per evaluation.
#[derive(Default)]
pub struct ChannelInput {
    /// Keys held down in the editor (empty unless the editor has the keyboard focus).
    editor_down: Vec<String>,
    /// Keys held down in the output windows (empty unless one of them has the focus).
    output_down: Vec<String>,
    /// Key presses seen since the last evaluation.
    pressed: Vec<String>,
    /// Last pointer position over an output window.
    mouse: Option<[f32; 2]>,
    /// Buttons held down over an output window: left, right, middle.
    buttons: [bool; 3],
    serial: u64,
}

/// Names of the keys held down, the modifiers included.
fn held(input: &InputState) -> Vec<String> {
    let mut names: Vec<String> = input.keys_down.iter().filter_map(|k| key_name(*k)).collect();
    let modifiers = input.modifiers;
    for (on, name) in [(modifiers.shift, "shift"), (modifiers.ctrl, "ctrl"), (modifiers.alt, "alt")] {
        if on {
            names.push(name.to_string());
        }
    }
    names
}

/// Names of the keys pressed during this frame (repeats of a held key excluded).
fn presses(input: &InputState) -> impl Iterator<Item = String> + '_ {
    input.events.iter().filter_map(|event| match event {
        Event::Key { key, pressed: true, repeat: false, .. } => key_name(*key),
        _ => None,
    })
}

impl ChannelInput {
    /// Called every frame from the editor: `active` tells whether its keys count (window focused,
    /// no text field being typed in).
    pub fn observe_editor(&mut self, input: &InputState, active: bool) {
        if !active {
            self.editor_down.clear();
            return;
        }
        self.editor_down = held(input);
        self.pressed.extend(presses(input));
    }

    /// Called before the output windows are drawn: their state is read again from scratch.
    pub fn begin_output(&mut self) {
        self.output_down.clear();
    }

    /// Called from an output window, with its own input and the rectangle it draws in.
    pub fn observe_output(&mut self, input: &InputState, focused: bool, area: Rect) {
        if focused {
            self.output_down = held(input);
            self.pressed.extend(presses(input));
        }
        let over = input.pointer.hover_pos().filter(|p| area.contains(*p));
        if let Some(pointer) = over {
            self.mouse = Some(normalise(pointer, area));
        }
        self.buttons = if over.is_some() {
            [PointerButton::Primary, PointerButton::Secondary, PointerButton::Middle]
                .map(|button| input.pointer.button_down(button))
        } else {
            [false; 3]
        };
    }

    /// The state to hand to the engine for the next evaluation. Presses are consumed: each one
    /// reaches the engine once.
    pub fn frame(&mut self) -> InputFrame {
        self.serial += 1;
        let mut keys_down = self.editor_down.clone();
        for key in &self.output_down {
            if !keys_down.contains(key) {
                keys_down.push(key.clone());
            }
        }
        InputFrame {
            serial: self.serial,
            keys_down,
            keys_pressed: std::mem::take(&mut self.pressed),
            mouse: self.mouse,
            buttons: self.buttons,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names_follow_the_node_vocabulary() {
        assert_eq!(key_name(Key::A).as_deref(), Some("a"));
        assert_eq!(key_name(Key::Z).as_deref(), Some("z"));
        assert_eq!(key_name(Key::Num7).as_deref(), Some("7"));
        assert_eq!(key_name(Key::F11).as_deref(), Some("f11"));
        assert_eq!(key_name(Key::Space).as_deref(), Some("space"));
        assert_eq!(key_name(Key::ArrowLeft).as_deref(), Some("left"));
        assert_eq!(key_name(Key::Questionmark), None);
    }

    #[test]
    fn pointer_is_normalised_to_the_window() {
        let area = Rect::from_min_size(Pos2::new(100.0, 50.0), egui::vec2(200.0, 100.0));
        assert_eq!(normalise(Pos2::new(100.0, 50.0), area), [0.0, 0.0]);
        assert_eq!(normalise(Pos2::new(250.0, 125.0), area), [0.75, 0.75]);
    }
}
