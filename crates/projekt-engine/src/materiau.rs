//! Matériaux et lumières de la scène 3D : ce que portent les nœuds `geometrie.materiau` et
//! `geometrie.lumiere` jusqu'au nœud `texture.rendu3d`. Ce sont des valeurs de port
//! `Geometrie` (voir [`crate::Geometrie`]) : un matériau est posé sur une géométrie, une
//! lumière est une géométrie vide.

/// Matériau d'un objet. Les textures sont les vues des nœuds Texture reliés au nœud Matériau.
#[derive(Clone)]
pub struct Materiau {
    /// Couleur de base RGBA linéaire (multipliée par la texture de couleur et par la couleur
    /// de chaque instance). L'alpha n'est pas utilisé : les objets sont opaques.
    pub couleur: [f32; 4],
    pub texture_couleur: Option<wgpu::TextureView>,
    /// Émission RGB déjà multipliée par l'intensité ; la texture d'émission la module.
    pub emission: [f32; 3],
    pub texture_emission: Option<wgpu::TextureView>,
    /// 0 : brillant (reflet fin et fort), 1 : mat (pas de reflet).
    pub rugosite: f32,
    /// Distance (unités du monde) dont la luminance de la texture de déplacement pousse les
    /// sommets le long de leur normale.
    pub deplacement: f32,
    pub texture_deplacement: Option<wgpu::TextureView>,
    /// Corps WGSL optionnel : définit `fn materiau(s: Surface) -> Surface` (voir `docs/scene-3d.md`).
    pub shader: Option<String>,
}

impl Default for Materiau {
    fn default() -> Self {
        Self {
            couleur: [1.0; 4],
            texture_couleur: None,
            emission: [0.0; 3],
            texture_emission: None,
            rugosite: 0.5,
            deplacement: 0.0,
            texture_deplacement: None,
            shader: None,
        }
    }
}

impl Materiau {
    /// Vrai si l'objet émet de la lumière (il alimente alors le halo).
    pub fn emet(&self) -> bool {
        self.emission.iter().any(|&c| c > 0.0)
    }
}

impl std::fmt::Debug for Materiau {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Materiau(couleur {:?}, émission {:?}, rugosité {})", self.couleur, self.emission, self.rugosite)
    }
}

/// Famille d'une lumière.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenreLumiere {
    /// Éclaire tout, sans direction.
    Ambiante,
    /// Rayons parallèles (le soleil).
    Directionnelle,
    /// Rayonne depuis un point, s'affaiblit avec la distance.
    Ponctuelle,
}

/// Une lumière de la scène.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lumiere {
    pub genre: GenreLumiere,
    /// Couleur RGB linéaire déjà multipliée par l'intensité.
    pub couleur: [f32; 3],
    /// Sens de propagation des rayons (directionnelle).
    pub direction: [f32; 3],
    pub position: [f32; 3],
    /// Distance à laquelle une lumière ponctuelle est à moitié moins intense.
    pub portee: f32,
}
