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
    /// Vidéo « large » : plus de 8 bits par composante (HEVC 10 bits, ProRes), ou chroma pleine
    /// ou à moitié résolution seulement en largeur (4:2:2, 4:4:4). Plan Y (largeur x hauteur
    /// échantillons de 16 bits petit-boutiens), suivi du plan UV **entrelacé** (U puis V pour
    /// chaque position de chroma, voir [`VideoFrame::chroma_largeur`] et
    /// [`VideoFrame::chroma_hauteur`]), toujours en 16 bits petit-boutiens, sans remplissage de
    /// lignes. [`VideoFrame::unite`] donne la valeur brute qui représente 1,0.
    Yuv16,
}

impl FrameFormat {
    /// Taille en octets d'une image de ce format.
    pub fn taille(self, largeur: u32, hauteur: u32) -> usize {
        let (l, h) = (largeur as usize, hauteur as usize);
        match self {
            FrameFormat::Rgba => l * h * 4,
            FrameFormat::Nv12 => l * h + (l.div_ceil(2) * 2) * h.div_ceil(2),
            // Borne supérieure (4:4:4) : la taille exacte dépend de la chroma de l'image.
            FrameFormat::Yuv16 => l * h * 2 * 3,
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
    /// Dimensions du plan de chroma (formats YUV : NV12 et `Yuv16`).
    pub chroma_largeur: u32,
    pub chroma_hauteur: u32,
    /// `Yuv16` seulement : valeur brute (échantillon de 16 bits) qui représente 1,0 :
    /// `1 << profondeur` pour des valeurs alignées à droite (yuv420p10 : 1024), `65536` pour
    /// des valeurs alignées à gauche (P010). Sans objet pour les autres formats (256).
    pub unite: f32,
    /// Vecteurs de mouvement de l'image (décodage logiciel avec l'option demandée).
    pub mouvement: Option<Box<ChampMouvement>>,
    /// Matrice de conversion YUV vers RGB annoncée par le flux (BT.709 si elle n'est pas dite).
    pub matrice: Matrice,
}

/// Matrice de conversion YUV vers RGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Matrice {
    /// BT.601 (définition standard).
    Bt601,
    /// BT.709 (HD, UHD SDR) : valeur par défaut quand le flux ne précise rien.
    #[default]
    Bt709,
    /// BT.2020 (UHD HDR, couleurs larges).
    Bt2020,
}

impl Matrice {
    /// Coefficients (Kr, Kb) de la matrice.
    pub fn coefficients(self) -> (f32, f32) {
        match self {
            Matrice::Bt601 => (0.299, 0.114),
            Matrice::Bt709 => (0.2126, 0.0722),
            Matrice::Bt2020 => (0.2627, 0.0593),
        }
    }
}

/// Côté, en pixels, d'une cellule d'un [`ChampMouvement`].
pub const CELLULE_MOUVEMENT: u32 = 8;

/// Déplacement par bloc d'une image, étalé sur une grille de cellules de
/// [`CELLULE_MOUVEMENT`] pixels couvrant toute l'image (un bloc rempli toutes les cellules
/// qu'il recouvre ; une cellule hors de tout bloc, ou intra, vaut zéro).
#[derive(Clone, Debug, PartialEq)]
pub struct ChampMouvement {
    /// Dimensions de la grille, en cellules.
    pub largeur: u32,
    pub hauteur: u32,
    /// (dx, dy) en pixels de la vidéo par cellule, ligne par ligne : `2 * largeur * hauteur`
    /// valeurs. Positif vers la droite et vers le bas : c'est le déplacement du contenu depuis
    /// son image de référence vers cette image.
    pub vecteurs: Vec<f32>,
}

impl ChampMouvement {
    /// Champ nul pour une image de `largeur` x `hauteur` pixels.
    pub fn nul(largeur: u32, hauteur: u32) -> Self {
        let (l, h) = (largeur.div_ceil(CELLULE_MOUVEMENT).max(1), hauteur.div_ceil(CELLULE_MOUVEMENT).max(1));
        Self { largeur: l, hauteur: h, vecteurs: vec![0.0; (l * h * 2) as usize] }
    }

    /// Remplit les cellules recouvertes par le bloc de coin (`x`, `y`) et de taille `l` x `h`.
    pub fn remplir(&mut self, x: i32, y: i32, l: i32, h: i32, dx: f32, dy: f32) {
        let c = CELLULE_MOUVEMENT as i32;
        let (x0, y0) = (x.div_euclid(c).max(0), y.div_euclid(c).max(0));
        let (x1, y1) = (((x + l + c - 1).div_euclid(c)).min(self.largeur as i32), ((y + h + c - 1).div_euclid(c)).min(self.hauteur as i32));
        for cy in y0..y1 {
            for cx in x0..x1 {
                let i = ((cy as u32 * self.largeur + cx as u32) * 2) as usize;
                self.vecteurs[i] = dx;
                self.vecteurs[i + 1] = dy;
            }
        }
    }

    /// Les vecteurs en flottants 16 bits (RG16Float), prêts pour un téléversement GPU.
    pub fn en_f16(&self) -> Vec<u8> {
        self.vecteurs.iter().flat_map(|v| f32_vers_f16(*v).to_le_bytes()).collect()
    }
}

/// Conversion f32 vers f16 (arrondi vers le bas, saturation à l'infini).
pub fn f32_vers_f16(v: f32) -> u16 {
    let b = v.to_bits();
    let signe = ((b >> 16) & 0x8000) as u16;
    let exp = ((b >> 23) & 0xff) as i32;
    let mant = b & 0x007f_ffff;
    if exp == 0xff {
        return signe | 0x7c00 | if mant != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1f {
        signe | 0x7c00
    } else if e <= 0 {
        if e < -10 {
            signe
        } else {
            let m = (mant | 0x0080_0000) >> (14 - e);
            signe | m as u16
        }
    } else {
        signe | ((e as u16) << 10) | (mant >> 13) as u16
    }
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
    fn conversion_f16() {
        assert_eq!(f32_vers_f16(0.0), 0);
        assert_eq!(f32_vers_f16(1.0), 0x3c00);
        assert_eq!(f32_vers_f16(-2.0), 0xc000);
        assert_eq!(f32_vers_f16(-3.5), 0xc300);
        assert_eq!(f32_vers_f16(1e9), 0x7c00);
    }

    #[test]
    fn bloc_de_mouvement_etale_sur_les_cellules() {
        let mut c = ChampMouvement::nul(64, 32);
        assert_eq!((c.largeur, c.hauteur), (8, 4));
        c.remplir(16, 8, 16, 16, 3.0, -2.0);
        let v = |c: &ChampMouvement, cx: usize, cy: usize| (c.vecteurs[(cy * 8 + cx) * 2], c.vecteurs[(cy * 8 + cx) * 2 + 1]);
        assert_eq!(v(&c, 2, 1), (3.0, -2.0));
        assert_eq!(v(&c, 3, 2), (3.0, -2.0));
        assert_eq!(v(&c, 4, 1), (0.0, 0.0));
        assert_eq!(v(&c, 2, 3), (0.0, 0.0));
        // Hors image : rogné sans paniquer.
        c.remplir(56, 24, 32, 32, 1.0, 1.0);
        assert_eq!(v(&c, 7, 3), (1.0, 1.0));
    }

    #[test]
    fn taille_des_formats() {
        assert_eq!(FrameFormat::Rgba.taille(4, 2), 32);
        assert_eq!(FrameFormat::Nv12.taille(4, 2), 8 + 4);
    }
}
