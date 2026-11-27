//! État GPU persistant d'un nœud : tampons de stockage et textures d'historique, créés à la
//! demande, gardés d'une image à l'autre et recréés quand leur taille change.
//!
//! Un opérateur garde un [`EtatGpu`] dans ses champs ; chaque accesseur rend la ressource et
//! `true` si elle vient d'être (re)créée (son contenu est alors à initialiser).

use std::collections::HashMap;

use projekt_graph::FormatTexture;

use crate::operateur::TextureNoeud;

/// Deux textures alternées : l'une est lue (image précédente), l'autre écrite, puis on
/// [`permute`](Self::permuter).
pub struct TextureHistorique {
    textures: [TextureNoeud; 2],
    courante: usize,
}

impl TextureHistorique {
    /// Texture à écrire pendant cette image.
    pub fn ecriture(&self) -> &TextureNoeud {
        &self.textures[self.courante]
    }

    /// Texture écrite à l'image précédente.
    pub fn precedente(&self) -> &TextureNoeud {
        &self.textures[1 - self.courante]
    }

    /// À appeler en fin d'image : l'image écrite devient la précédente.
    pub fn permuter(&mut self) {
        self.courante = 1 - self.courante;
    }
}

/// Profondeur 32 bits, utilisée par les rendus 3D.
pub const FORMAT_PROFONDEUR: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Texture de profondeur et sa vue.
pub struct TamponProfondeur {
    pub texture: wgpu::Texture,
    pub vue: wgpu::TextureView,
    pub largeur: u32,
    pub hauteur: u32,
}

impl TamponProfondeur {
    pub fn new(device: &wgpu::Device, largeur: u32, hauteur: u32) -> Self {
        Self::avec_echantillons(device, largeur, hauteur, 1)
    }

    /// Profondeur multi-échantillonnée (`echantillons` : 1 ou 4), pour un rendu MSAA.
    pub fn avec_echantillons(device: &wgpu::Device, largeur: u32, hauteur: u32, echantillons: u32) -> Self {
        let (largeur, hauteur) = (largeur.max(1), hauteur.max(1));
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("projekt.profondeur"),
            size: wgpu::Extent3d { width: largeur, height: hauteur, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: echantillons,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT_PROFONDEUR,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let vue = texture.create_view(&Default::default());
        Self { texture, vue, largeur, hauteur }
    }
}

/// Ressources GPU nommées d'un nœud.
#[derive(Default)]
pub struct EtatGpu {
    tampons: HashMap<String, (wgpu::Buffer, u64)>,
    historiques: HashMap<String, (TextureHistorique, [u32; 2], FormatTexture)>,
    profondeurs: HashMap<String, TamponProfondeur>,
}

impl EtatGpu {
    /// Tampon de stockage `nom` de `taille` octets (lisible, écrivable par un shader, copiable
    /// dans les deux sens). Recréé (à zéro) si la taille change.
    pub fn tampon_stockage(&mut self, device: &wgpu::Device, nom: &str, taille: u64) -> (&wgpu::Buffer, bool) {
        let taille = taille.max(4).next_multiple_of(4);
        let neuf = self.tampons.get(nom).is_none_or(|(_, t)| *t != taille);
        if neuf {
            let tampon = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("projekt.tampon_stockage"),
                size: taille,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_SRC
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::VERTEX
                    | wgpu::BufferUsages::INDEX,
                mapped_at_creation: false,
            });
            self.tampons.insert(nom.to_string(), (tampon, taille));
        }
        (&self.tampons[nom].0, neuf)
    }

    /// Texture d'historique `nom` (paire alternée), recréée si la taille ou le format change.
    pub fn texture_historique(
        &mut self,
        device: &wgpu::Device,
        nom: &str,
        largeur: u32,
        hauteur: u32,
        format: FormatTexture,
    ) -> (&mut TextureHistorique, bool) {
        let taille = [largeur.max(1), hauteur.max(1)];
        let neuf = self.historiques.get(nom).is_none_or(|(_, t, f)| *t != taille || *f != format);
        if neuf {
            let creer = || crate::creer_texture(device, taille[0], taille[1], format, "projekt.historique");
            let h = TextureHistorique { textures: [creer(), creer()], courante: 0 };
            self.historiques.insert(nom.to_string(), (h, taille, format));
        }
        (&mut self.historiques.get_mut(nom).expect("historique").0, neuf)
    }

    /// Tampon de profondeur `nom`, recréé si la taille change.
    pub fn profondeur(&mut self, device: &wgpu::Device, nom: &str, largeur: u32, hauteur: u32) -> (&TamponProfondeur, bool) {
        let (l, h) = (largeur.max(1), hauteur.max(1));
        let neuf = self.profondeurs.get(nom).is_none_or(|p| (p.largeur, p.hauteur) != (l, h));
        if neuf {
            self.profondeurs.insert(nom.to_string(), TamponProfondeur::new(device, l, h));
        }
        (&self.profondeurs[nom], neuf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::moteur;

    #[test]
    fn les_ressources_sont_recreees_au_changement_de_taille() {
        let Some(e) = moteur() else { return };
        let d = e.device();
        let mut s = EtatGpu::default();
        assert!(s.tampon_stockage(d, "t", 64).1);
        assert!(!s.tampon_stockage(d, "t", 64).1);
        assert!(s.tampon_stockage(d, "t", 128).1);
        assert!(s.texture_historique(d, "h", 16, 16, FormatTexture::Rgba8).1);
        assert!(!s.texture_historique(d, "h", 16, 16, FormatTexture::Rgba8).1);
        assert!(s.texture_historique(d, "h", 32, 16, FormatTexture::Rgba8).1);
        assert!(s.profondeur(d, "p", 8, 8).1);
        assert!(!s.profondeur(d, "p", 8, 8).1);
        assert!(s.profondeur(d, "p", 8, 9).1);
        let (h, _) = s.texture_historique(d, "h", 32, 16, FormatTexture::Rgba8);
        let avant = h.ecriture().texture.clone();
        h.permuter();
        assert_eq!(h.precedente().texture, avant);
    }
}
