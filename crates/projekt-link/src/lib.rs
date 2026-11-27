//! Réception de Projekt Link côté Projekt (contrat : docs/projekt-link.md).
//!
//! Un thread dédié écoute l'OSC en UDP et met à jour un état partagé. Le rendu lit un instantané
//! copié (`LinkHandle::snapshot`), sans tenir le verrou plus que la durée d'une copie.

mod server;
mod state;

pub use projekt_link_core::{Control, DEFAULT_PORT, parse_port, port_from_env};
pub use server::{LinkHandle, StatusInfo};
pub use state::{
    Attack, HeldNote, LinkSnapshot, LinkState, MACROS, PRESENCE_TIMEOUT, SLOTS, SlotSnapshot, TransportSnapshot,
};
