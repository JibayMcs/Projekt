//! Aides communes aux opérateurs `ableton.*` (état Ableton, voir `Contexte::ableton`).

use crate::Params;
use projekt_link::SLOTS;

/// Slot Ableton choisi par le paramètre `slot` (1 à 16, borné).
pub(crate) fn slot(p: &Params<'_>) -> u8 {
    p.entier("slot").clamp(1, SLOTS as i32) as u8
}
