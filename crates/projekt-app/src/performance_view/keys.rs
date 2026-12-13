//! Keyboard routing of the performance view: a key becomes an [`Action`], or nothing.
//!
//! [`route`] and [`from_outputs`] are pure (tested); [`read`] takes the key presses out of the egui input so the editor
//! shortcuts (Space = pause, Backspace = delete...) do not also see them.

use egui::{Context, Event, Key, Modifiers};

/// What a key asks of the performance view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Switches between the editor and the performance view (F10).
    Toggle,
    /// Next cue (Space).
    Go,
    /// Previous cue (Backspace).
    Back,
    /// The pad at this position of the grid, from 0 (keys 1 to 9).
    Pad(usize),
    /// Fade to black, or back (B).
    Black,
}

/// Keys the view listens to.
pub const KEYS: [Key; 13] = [
    Key::F10,
    Key::Space,
    Key::Backspace,
    Key::B,
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];

/// Action of a key press. `active`: the performance view is shown; `typing`: a text field has the
/// focus. F10 works everywhere (it types nothing, and it is the way out); the others only in the
/// view and never while typing. A key with a modifier (Ctrl+B...) is not a performance key.
pub fn route(key: Key, modifiers: Modifiers, active: bool, typing: bool) -> Option<Action> {
    if modifiers.any() {
        return None;
    }
    if key == Key::F10 {
        return Some(Action::Toggle);
    }
    if !active || typing {
        return None;
    }
    match key {
        Key::Space => Some(Action::Go),
        Key::Backspace => Some(Action::Back),
        Key::B => Some(Action::Black),
        Key::Num1 => Some(Action::Pad(0)),
        Key::Num2 => Some(Action::Pad(1)),
        Key::Num3 => Some(Action::Pad(2)),
        Key::Num4 => Some(Action::Pad(3)),
        Key::Num5 => Some(Action::Pad(4)),
        Key::Num6 => Some(Action::Pad(5)),
        Key::Num7 => Some(Action::Pad(6)),
        Key::Num8 => Some(Action::Pad(7)),
        Key::Num9 => Some(Action::Pad(8)),
        _ => None,
    }
}

/// Key presses of this frame that mean an action (a key held down does not repeat), removed from
/// the input.
pub fn read(ctx: &Context, active: bool, typing: bool) -> Vec<Action> {
    ctx.input_mut(|i| {
        let mut actions = Vec::new();
        i.events.retain(|e| {
            let Event::Key { key, pressed: true, repeat, modifiers, .. } = e else { return true };
            if !KEYS.contains(key) {
                return true;
            }
            match route(*key, *modifiers, active, typing) {
                Some(a) => {
                    if !*repeat {
                        actions.push(a);
                    }
                    false
                }
                None => true,
            }
        });
        actions
    })
}

/// Actions read in the output windows this frame that still have to run, `main` being the ones
/// already run from the main window. An output window that has the focus gets the key presses the
/// main window does not see; when both see the same press (the same action in both lists), it runs
/// only once. Each action of `main` cancels one equal action of `outputs`.
pub fn from_outputs(main: &[Action], outputs: &[Action]) -> Vec<Action> {
    let mut seen = main.to_vec();
    outputs
        .iter()
        .copied()
        .filter(|a| match seen.iter().position(|m| m == a) {
            Some(i) => {
                seen.swap_remove(i);
                false
            }
            None => true,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers::NONE;

    #[test]
    fn space_is_go_and_backspace_is_back() {
        assert_eq!(route(Key::Space, NONE, true, false), Some(Action::Go));
        assert_eq!(route(Key::Backspace, NONE, true, false), Some(Action::Back));
    }

    #[test]
    fn digits_one_to_nine_are_the_first_nine_pads() {
        let digits = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
        for (i, k) in digits.into_iter().enumerate() {
            assert_eq!(route(k, NONE, true, false), Some(Action::Pad(i)));
        }
        assert_eq!(route(Key::Num0, NONE, true, false), None);
    }

    #[test]
    fn b_is_black() {
        assert_eq!(route(Key::B, NONE, true, false), Some(Action::Black));
    }

    #[test]
    fn f10_toggles_the_view_from_both_sides() {
        assert_eq!(route(Key::F10, NONE, true, false), Some(Action::Toggle));
        assert_eq!(route(Key::F10, NONE, false, false), Some(Action::Toggle));
    }

    #[test]
    fn outside_the_view_the_other_keys_do_nothing() {
        for k in KEYS.into_iter().filter(|k| *k != Key::F10) {
            assert_eq!(route(k, NONE, false, false), None, "{k:?}");
        }
    }

    #[test]
    fn while_typing_only_f10_stays_active() {
        for k in KEYS {
            let expected = (k == Key::F10).then_some(Action::Toggle);
            assert_eq!(route(k, NONE, true, true), expected, "{k:?}");
        }
    }

    #[test]
    fn a_key_with_a_modifier_is_not_a_performance_key() {
        assert_eq!(route(Key::B, Modifiers::COMMAND, true, false), None);
        assert_eq!(route(Key::Space, Modifiers::SHIFT, true, false), None);
        assert_eq!(route(Key::F10, Modifiers::ALT, true, false), None);
    }

    #[test]
    fn a_key_seen_only_by_an_output_window_runs() {
        assert_eq!(from_outputs(&[], &[Action::Go, Action::Pad(2)]), vec![Action::Go, Action::Pad(2)]);
    }

    #[test]
    fn a_key_seen_by_both_windows_runs_once() {
        assert_eq!(from_outputs(&[Action::Toggle], &[Action::Toggle]), vec![]);
        assert_eq!(from_outputs(&[Action::Black, Action::Go], &[Action::Go]), vec![]);
    }

    #[test]
    fn each_main_press_cancels_one_output_press_only() {
        assert_eq!(from_outputs(&[Action::Go], &[Action::Go, Action::Go]), vec![Action::Go]);
        assert_eq!(from_outputs(&[Action::Go], &[Action::Back]), vec![Action::Back]);
    }

    #[test]
    fn reading_removes_the_keys_it_handles_and_keeps_the_others() {
        let ctx = Context::default();
        let mut raw = egui::RawInput::default();
        let key = |k: Key, repeat: bool| Event::Key { key: k, physical_key: None, pressed: true, repeat, modifiers: NONE };
        raw.events = vec![key(Key::Space, false), key(Key::Space, true), key(Key::A, false), key(Key::Num2, false)];
        let mut out = Vec::new();
        let mut left = 0;
        let mut output = ctx.run_ui(raw, |ui| {
            out = read(ui.ctx(), true, false);
            left = ui.ctx().input(|i| i.events.len());
        });
        output.textures_delta.clear();
        assert_eq!(out, vec![Action::Go, Action::Pad(1)], "a repeat is swallowed but does not fire again");
        assert_eq!(left, 1, "the A key stays for the others");
    }
}
