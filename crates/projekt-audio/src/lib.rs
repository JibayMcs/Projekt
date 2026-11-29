//! Capture d'une entrée audio (cpal : ALSA ou PipeWire sous Linux, WASAPI sous Windows) et
//! analyse hors du rendu : FFT, trois bandes basses / médiums / aigus à gain automatique doux,
//! niveau RMS et attaques par bande (flux spectral à seuil adaptatif).
//!
//! - [`Analyseur`] : l'analyse seule, sur des échantillons mono (aucun périphérique requis, c'est
//!   ce qui est testé).
//! - [`partage`] : l'entrée d'un périphérique, démarrée au premier usage et partagée entre les
//!   nœuds qui la demandent ; [`EntreeAudio::instantane`] se lit sans bloquer.
//! - [`LecteurFichier`] : lecture d'un fichier mp3, wav, flac ou ogg (décodage Rust pur), avec ou
//!   sans sortie audio, et son analyse.
//! - [`SORTIE_SYSTEME`] : le son joué par la machine (monitor de la sortie par défaut sous Linux,
//!   loopback WASAPI sous Windows), proposé en tête de [`peripheriques`], suivi des sorties précises « sortie : <nom> » captées en
//!   loopback ([`Genre`] distingue les catégories).

mod analyse;
mod decodage;
mod lecteur;
#[cfg(target_os = "linux")]
mod pulse;
mod service;

pub use analyse::{Analyseur, FENETRE, Mesure, PAS};
pub use decodage::{Piste, decoder};
pub use lecteur::{LecteurFichier, sorties, transport};
pub use service::{
    EntreeAudio, Genre, Instantane, PREFIXE_SORTIE, SORTIE_SYSTEME, genre_de, nom_affiche, partage,
    peripheriques, peripheriques_par_genre,
};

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
