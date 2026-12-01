//! Helpers shared by the `ableton.*` operators (Ableton state, see `Context::ableton`).

use crate::Params;
use projekt_link::SLOTS;

/// Ableton slot chosen by the `slot` parameter (1 to 16, clamped).
pub(crate) fn slot(p: &Params<'_>) -> u8 {
    p.int("slot").clamp(1, SLOTS as i32) as u8
}
