//! Undo and redo requested by an agent: only on its own changes.

use projekt_graph::{History, Origin};

/// Message returned when the agent wants to undo a gesture of the user.
pub const UNDO_REFUSED: &str = "undo refused: the last change comes from the user (move, setting changed on screen...), not from the MCP. Undo it with Ctrl+Z in Projekt, or call again with force=true to undo anyway.";
/// Message returned when the agent wants to redo a gesture of the user.
pub const REDO_REFUSED: &str = "redo refused: the change to redo comes from the user, not from the MCP. Redo it with Ctrl+Shift+Z in Projekt, or call again with force=true to redo anyway.";

/// Undoes the last history entry if it comes from the MCP (or if `force`). Returns true if
/// something was undone, false if there was nothing to undo.
pub fn undo_from_mcp(h: &mut History, force: bool) -> Result<bool, String> {
    if !force && h.origin_of_undo() == Some(Origin::User) {
        return Err(UNDO_REFUSED.into());
    }
    h.undo().map(|a| a.is_some()).map_err(|e| e.to_string())
}

/// Redoes the last undone entry if it comes from the MCP (or if `force`), like
/// [`undo_from_mcp`].
pub fn redo_from_mcp(h: &mut History, force: bool) -> Result<bool, String> {
    if !force && h.origin_of_redo() == Some(Origin::User) {
        return Err(REDO_REFUSED.into());
    }
    h.redo().map(|a| a.is_some()).map_err(|e| e.to_string())
}
