//! Capture d'une entrée audio (cpal : ALSA ou PipeWire sous Linux, WASAPI sous Windows) et
//! analyse hors du rendu : FFT, trois bandes basses / médiums / aigus à gain automatique doux,
//! niveau RMS et attaques par bande (flux spectral à seuil adaptatif).
//!
//! - [`Analyseur`] : l'analyse seule, sur des échantillons mono (aucun périphérique requis, c'est
//!   ce qui est testé).
//! - [`partage`] : l'entrée d'un périphérique, démarrée au premier usage et partagée entre les
//!   nœuds qui la demandent ; [`EntreeAudio::instantane`] se lit sans bloquer.

mod analyse;
mod service;

pub use analyse::{Analyseur, FENETRE, Mesure, PAS};
pub use service::{EntreeAudio, Instantane, partage, peripheriques};

/// Noms des canaux publiés par une entrée, dans l'ordre de [`Instantane::valeurs`].
pub const NOMS_CANAUX: [&str; 7] = [
    "basses",
    "mediums",
    "aigus",
    "niveau",
    "attaque_basses",
    "attaque_mediums",
    "attaque_aigus",
];
