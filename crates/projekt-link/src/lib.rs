//! Projekt Link receiver on the Projekt side (contract: docs/projekt-link.md).
//!
//! A dedicated thread listens for OSC over UDP and updates a shared state. Rendering reads a
//! copied snapshot (`LinkHandle::snapshot`), holding the lock no longer than a copy takes.

mod control;
mod server;
mod state;

pub use control::{ALL_NOTES_OFF, CONTROL_TIMEOUT, ControlEndpoint, ControlSender, SendError};
pub use projekt_link_core::{ANALYSIS_VALUES, Control, ControlMessage, DEFAULT_PORT, parse_port, port_from_env};
pub use server::{LinkHandle, StatusInfo};
pub use state::{
    ANALYSIS_TIMEOUT, Attack, HeldNote, LinkSnapshot, LinkState, MACROS, PRESENCE_TIMEOUT, SLOTS, SlotSnapshot, TransportSnapshot,
};
