//! Coeur de Projekt Link (voir docs/projekt-link.md a la racine du depot).
//!
//! Aucune dependance externe. Le thread audio n'utilise que `Emitter` : il pousse des `Event`
//! (type `Copy`) dans une file SPSC sans verrou et sans allocation. Le thread d'envoi encode en
//! OSC et envoie en UDP.

pub mod emitter;
pub mod launch;
pub mod master;
pub mod osc;
pub mod queue;
pub mod sender;
pub mod status;

pub use emitter::{Emitter, Frame, MasterState, TransportSnapshot};
pub use launch::{default_path, launch_projekt, LaunchOutcome};
pub use queue::{channel, Consumer, Producer};
pub use master::{start_master, MasterApi};
pub use sender::{Kind, SenderHandle};
pub use status::{StatusShared, StatusSnapshot};

pub const DEFAULT_PORT: u16 = 47810;
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Taille de la file entre le thread audio et le thread d'envoi (puissance de 2).
pub const QUEUE_CAPACITY: usize = 4096;

/// Trames par bloc audio envoye a Projekt (contrat : 256 a 1024).
pub const AUDIO_BLOCK_FRAMES: usize = 512;
pub const AUDIO_BLOCK_MAX_FRAMES: usize = 1024;
/// Blocs audio prealloues dans la file (~2,7 s a 48 kHz avec des blocs de 512 trames).
pub const AUDIO_QUEUE_BLOCKS: usize = 256;

/// Commande `/projekt/control` (voir le contrat, version 2).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    Scene(i32),
    Black(f32),
    Fullscreen(bool),
    Capture(bool),
    Export { width: i32, height: i32, fps: i32 },
    ExportCancel,
}

/// Bloc audio stereo (int16 entrelace) a envoyer. `Copy` et de taille fixe : aucune allocation.
#[derive(Clone, Copy)]
pub struct AudioBlock {
    /// position du bloc en echantillons depuis le temps 0 du morceau
    pub sample_pos: i64,
    /// position du bloc en temps
    pub beats: f64,
    pub sample_rate: i32,
    /// nombre de trames (2 valeurs int16 par trame dans `pcm`)
    pub frames: u16,
    pub pcm: [i16; AUDIO_BLOCK_MAX_FRAMES * 2],
}

impl AudioBlock {
    pub const fn empty() -> Self {
        Self { sample_pos: 0, beats: 0.0, sample_rate: 44100, frames: 0, pcm: [0; AUDIO_BLOCK_MAX_FRAMES * 2] }
    }
}

/// Un evenement a envoyer. `Copy` : aucune allocation pour le pousser.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Note { slot: u8, note: u8, velocity: f32, channel: u8 },
    Macro { slot: u8, index: u8, value: f32 },
    Level { slot: u8, rms: f32, peak: f32 },
    Transport { playing: bool, bpm: f32, beats: f32, num: i32, den: i32 },
    Control(Control),
}

/// Port : `PROJEKT_LINK_PORT` si valide, sinon 47810.
pub fn parse_port(value: Option<&str>) -> u16 {
    value
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|p| *p != 0)
        .unwrap_or(DEFAULT_PORT)
}

pub fn port_from_env() -> u16 {
    parse_port(std::env::var("PROJEKT_LINK_PORT").ok().as_deref())
}

/// Demarre le thread d'envoi vers 127.0.0.1:port et renvoie l'emetteur (cote audio) et la poignee du thread.
pub fn start(kind: Kind, initial_slot: u8) -> std::io::Result<(Emitter, SenderHandle)> {
    let (producer, consumer) = channel(QUEUE_CAPACITY);
    let slot = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(initial_slot));
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port_from_env()));
    let handle = sender::spawn(addr, kind, slot.clone(), consumer, None)?;
    Ok((Emitter::new(producer, slot, kind == Kind::Fx), handle))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_par_defaut_et_surcharge() {
        assert_eq!(parse_port(None), 47810);
        assert_eq!(parse_port(Some("50000")), 50000);
        assert_eq!(parse_port(Some(" 50001 ")), 50001);
        assert_eq!(parse_port(Some("abc")), 47810);
        assert_eq!(parse_port(Some("0")), 47810);
        assert_eq!(parse_port(Some("70000")), 47810);
    }
}
