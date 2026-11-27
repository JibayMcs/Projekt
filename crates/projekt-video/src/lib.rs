//! Décodage vidéo de Projekt.
//!
//! Sans la feature cargo `ffmpeg`, le crate n'expose que les types (images, accélérateurs,
//! erreurs). Avec la feature, le module [`decoder`] ouvre un fichier, choisit un accélérateur
//! matériel (NVDEC, D3D11VA, VAAPI), décode, rapatrie les images en mémoire et les convertit
//! en RGBA ou NV12. Le zéro-copie vers wgpu est hors périmètre (voir docs/video-v3.md).

use std::fmt;
use std::str::FromStr;

#[cfg(feature = "ffmpeg")]
pub mod decoder;
#[cfg(feature = "ffmpeg")]
pub mod lecteur;
#[cfg(feature = "ffmpeg")]
pub use lecteur::Lecteur;
#[cfg(feature = "ffmpeg")]
pub use decoder::{DecodeStage, DecoderOptions, StreamInfo, VideoDecoder};

/// Accélérateur matériel demandé pour le décodage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HwBackend {
    /// Choisit le meilleur disponible selon la plateforme, puis le logiciel.
    Auto,
    /// NVDEC via CUDA (cartes NVIDIA, Linux et Windows).
    Cuda,
    /// Direct3D 11 Video Acceleration (Windows).
    D3d11va,
    /// VA-API (Linux : Intel, AMD).
    Vaapi,
    /// Décodage logiciel uniquement.
    Aucun,
}

impl HwBackend {
    /// Nom court utilisé en ligne de commande et dans les rapports.
    pub fn nom(self) -> &'static str {
        match self {
            HwBackend::Auto => "auto",
            HwBackend::Cuda => "cuda",
            HwBackend::D3d11va => "d3d11va",
            HwBackend::Vaapi => "vaapi",
            HwBackend::Aucun => "aucun",
        }
    }
}

impl fmt::Display for HwBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.nom())
    }
}

impl FromStr for HwBackend {
    type Err = VideoError;
    fn from_str(s: &str) -> Result<Self, VideoError> {
        match s.to_ascii_lowercase().as_str() {
            "auto" => Ok(HwBackend::Auto),
            "cuda" | "nvdec" => Ok(HwBackend::Cuda),
            "d3d11va" | "d3d11" => Ok(HwBackend::D3d11va),
            "vaapi" => Ok(HwBackend::Vaapi),
            "aucun" | "none" | "logiciel" | "cpu" => Ok(HwBackend::Aucun),
            autre => Err(VideoError::AcceleraterInconnu(autre.to_string())),
        }
    }
}

/// Format des pixels d'une [`VideoFrame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameFormat {
    /// 4 octets par pixel (R, G, B, A), lignes sans remplissage.
    Rgba,
    /// Plan Y (largeur x hauteur) suivi du plan UV entrelacé (largeur x hauteur/2, arrondi
    /// au-dessus), lignes sans remplissage.
    Nv12,
}

impl FrameFormat {
    /// Taille en octets d'une image de ce format.
    pub fn taille(self, largeur: u32, hauteur: u32) -> usize {
        let (l, h) = (largeur as usize, hauteur as usize);
        match self {
            FrameFormat::Rgba => l * h * 4,
            FrameFormat::Nv12 => l * h + (l.div_ceil(2) * 2) * h.div_ceil(2),
        }
    }
}

/// Une image décodée en mémoire système.
#[derive(Clone, Debug)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub format: FrameFormat,
    /// Horodatage de présentation en secondes, s'il est connu.
    pub pts_secondes: Option<f64>,
    /// Vrai si les valeurs YUV occupent toute la plage 0 à 255 (sinon plage limitée, 16 à
    /// 235 pour Y et 16 à 240 pour UV). Sans effet pour le RGBA.
    pub plage_complete: bool,
    /// Pixels, lignes contiguës (voir [`FrameFormat`]).
    pub data: Vec<u8>,
}

/// Erreurs du décodage vidéo.
#[derive(Debug, thiserror::Error)]
pub enum VideoError {
    #[error("accélérateur inconnu : {0}")]
    AcceleraterInconnu(String),
    #[error("aucun flux vidéo dans le fichier")]
    AucunFluxVideo,
    #[error("accélérateur {0} indisponible : {1}")]
    AccelerateurIndisponible(HwBackend, String),
    #[error("ffmpeg : {0}")]
    Ffmpeg(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyse_des_accelerateurs() {
        assert_eq!("cuda".parse::<HwBackend>().unwrap(), HwBackend::Cuda);
        assert_eq!("AUCUN".parse::<HwBackend>().unwrap(), HwBackend::Aucun);
        assert!("xyz".parse::<HwBackend>().is_err());
    }

    #[test]
    fn taille_des_formats() {
        assert_eq!(FrameFormat::Rgba.taille(4, 2), 32);
        assert_eq!(FrameFormat::Nv12.taille(4, 2), 8 + 4);
    }
}
