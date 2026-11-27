//! Annulation et rétablissement demandés par un agent : seulement sur ses propres modifications.

use projekt_graph::{History, Origin};

/// Message renvoyé quand l'agent veut annuler un geste de l'utilisateur.
pub const REFUS_ANNULER: &str = "annulation refusée : la dernière modification vient de l'utilisateur (déplacement, réglage à l'écran...), pas du MCP. Annuler avec Ctrl+Z dans Projekt, ou relancer avec force=true pour annuler quand même.";
/// Message renvoyé quand l'agent veut rétablir un geste de l'utilisateur.
pub const REFUS_REFAIRE: &str = "rétablissement refusé : la modification à rétablir vient de l'utilisateur, pas du MCP. Rétablir avec Ctrl+Maj+Z dans Projekt, ou relancer avec force=true pour rétablir quand même.";

/// Annule la dernière entrée de l'historique si elle vient du MCP (ou si `force`). Renvoie
/// vrai si une annulation a eu lieu, faux s'il n'y avait rien à annuler.
pub fn annuler_depuis_mcp(h: &mut History, force: bool) -> Result<bool, String> {
    if !force && h.origin_of_undo() == Some(Origin::User) {
        return Err(REFUS_ANNULER.into());
    }
    h.undo().map(|a| a.is_some()).map_err(|e| e.to_string())
}

/// Rétablit la dernière entrée annulée si elle vient du MCP (ou si `force`), comme
/// [`annuler_depuis_mcp`].
pub fn refaire_depuis_mcp(h: &mut History, force: bool) -> Result<bool, String> {
    if !force && h.origin_of_redo() == Some(Origin::User) {
        return Err(REFUS_REFAIRE.into());
    }
    h.redo().map(|a| a.is_some()).map_err(|e| e.to_string())
}
