//! Keyboard and mouse state read by the `channels.keyboard` and `channels.mouse` nodes.
//!
//! The application fills one [`InputFrame`] per frame (see [`crate::Engine::set_input`]), only
//! with what the user did on the output window or on the editor. Headless mode and tests inject
//! simulated events. The engine itself reads no device: this is plain data.

/// Keyboard and mouse state of one frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InputFrame {
    /// Frame number. A node handles the key presses of a frame once, even if it is evaluated
    /// several times in the same frame.
    pub serial: u64,
    /// Names of the keys held down, lowercase (`a`, `space`, `shift`, `up`...). Empty when no
    /// window has the keyboard focus.
    pub keys_down: Vec<String>,
    /// Names of the keys pressed since the previous frame.
    pub keys_pressed: Vec<String>,
    /// Pointer position over the output window, normalised to 0..1 (origin at the top left).
    /// `None` while the pointer has never entered the window; a node then keeps its last position.
    pub mouse: Option<[f32; 2]>,
    /// Buttons held down over the output window: left, right, middle.
    pub buttons: [bool; 3],
}

#[cfg(test)]
mod tests {
    use super::InputFrame;

    #[test]
    fn default_frame_is_empty() {
        let frame = InputFrame::default();
        assert_eq!(frame.serial, 0);
        assert!(frame.keys_down.is_empty() && frame.keys_pressed.is_empty());
        assert_eq!(frame.mouse, None);
        assert_eq!(frame.buttons, [false; 3]);
    }
}
