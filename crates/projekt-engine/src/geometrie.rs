//! Géométrie 3D : la représentation partagée des nœuds du type de port `Geometrie`.
//!
//! Une [`Geometrie`] est un [`Maillage`] (sommets position / normale / uv et indices, partagé
//! par `Rc` : une Transformation ou des Instances ne copient jamais les sommets) et une liste
//! d'[`Instance`] (matrice 4x4 et couleur). Un maillage simple a une seule instance
//! d'identité blanche. Les tampons GPU (sommets, indices, arêtes, instances, texture) sont
//! créés à la demande, une seule fois, puis réutilisés par tous les nœuds qui dessinent la
//! géométrie.
//!
//! Repère : main droite, Y vers le haut. Les triangles sont orientés « face avant
//! anti-horaire » vue de l'extérieur, les normales sortent de la surface. L'origine des `uv`
//! est en haut à gauche de l'image (comme les textures du moteur et glTF) ; les maillages
//! fermés répètent leurs sommets sur la couture pour que les `uv` n'aient pas de saut.

use std::cell::OnceCell;
use std::collections::HashSet;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

use wgpu::util::DeviceExt;

use crate::materiau::{Lumiere, Materiau};
use crate::rendu3d::{Mat4, identite, multiplier};

/// Nombre maximal d'instances d'une géométrie et de sommets d'un maillage cuit (garde-fou).
pub const INSTANCES_MAX: usize = 1_000_000;
pub const SOMMETS_MAX: usize = 8_000_000;

/// Un sommet : position, normale (unitaire) et coordonnée de texture. 32 octets.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Sommet {
    pub position: [f32; 3],
    pub normale: [f32; 3],
    pub uv: [f32; 2],
}

/// Une instance d'un maillage : matrice de modèle (colonnes) et couleur RGBA linéaire. 80 octets.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Instance {
    pub matrice: Mat4,
    pub couleur: [f32; 4],
}

impl Instance {
    pub fn identite() -> Self {
        Self { matrice: identite(), couleur: [1.0; 4] }
    }
}

/// Image RGBA 8 bits portée par un maillage (texture de base d'un glTF).
pub type ImageRgba = image::RgbaImage;

/// Sommets, indices et texture éventuelle : la partie partagée d'une géométrie.
pub struct Maillage {
    pub sommets: Vec<Sommet>,
    /// Triangles : trois indices par face.
    pub indices: Vec<u32>,
    pub texture: Option<Rc<ImageRgba>>,
    gpu: OnceCell<TamponsMaillage>,
    gpu_texture: OnceCell<(wgpu::Texture, wgpu::TextureView)>,
}

/// Tampons GPU d'un maillage.
pub struct TamponsMaillage {
    pub sommets: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub nb_indices: u32,
    /// Arêtes uniques (deux indices par arête), pour le fil de fer.
    pub aretes: wgpu::Buffer,
    pub nb_aretes: u32,
}

impl Maillage {
    pub fn new(sommets: Vec<Sommet>, indices: Vec<u32>) -> Self {
        Self { sommets, indices, texture: None, gpu: OnceCell::new(), gpu_texture: OnceCell::new() }
    }

    pub fn avec_texture(mut self, texture: Option<Rc<ImageRgba>>) -> Self {
        self.texture = texture;
        self
    }

    pub fn nb_triangles(&self) -> usize {
        self.indices.len() / 3
    }

    /// Boîte englobante (min, max), `None` si le maillage est vide.
    pub fn bornes(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut it = self.sommets.iter().map(|s| s.position);
        let premier = it.next()?;
        Some(it.fold((premier, premier), |(mut mn, mut mx), p| {
            for k in 0..3 {
                mn[k] = mn[k].min(p[k]);
                mx[k] = mx[k].max(p[k]);
            }
            (mn, mx)
        }))
    }

    /// Arêtes uniques du maillage (paires d'indices, la plus petite d'abord).
    pub fn aretes(&self) -> Vec<u32> {
        let mut vues = HashSet::new();
        let mut aretes = Vec::new();
        for t in self.indices.chunks_exact(3) {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                // Les sommets dédoublés d'une couture ont la même position : on les confond.
                let cle = (a.min(b), a.max(b));
                if a != b && vues.insert(cle) {
                    aretes.extend([cle.0, cle.1]);
                }
            }
        }
        aretes
    }

    /// Tampons GPU, créés à la première demande.
    pub fn tampons(&self, device: &wgpu::Device) -> &TamponsMaillage {
        self.gpu.get_or_init(|| {
            let creer = |octets: &[u8], usage: wgpu::BufferUsages| {
                // Un tampon vide est invalide : un mot de remplissage, jamais dessiné (nombre nul).
                let vide = [0u8; 16];
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("projekt.geometrie"),
                    contents: if octets.is_empty() { &vide } else { octets },
                    usage,
                })
            };
            let aretes = self.aretes();
            TamponsMaillage {
                sommets: creer(bytemuck::cast_slice(&self.sommets), wgpu::BufferUsages::VERTEX),
                indices: creer(bytemuck::cast_slice(&self.indices), wgpu::BufferUsages::INDEX),
                nb_indices: self.indices.len() as u32,
                aretes: creer(bytemuck::cast_slice(&aretes), wgpu::BufferUsages::INDEX),
                nb_aretes: aretes.len() as u32,
            }
        })
    }

    /// Vue GPU de la texture du maillage, si elle en a une.
    pub fn vue_texture(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<&wgpu::TextureView> {
        let image = self.texture.as_ref()?;
        Some(
            &self
                .gpu_texture
                .get_or_init(|| {
                    let (l, h) = image.dimensions();
                    let texture = device.create_texture_with_data(
                        queue,
                        &wgpu::TextureDescriptor {
                            label: Some("projekt.geometrie.texture"),
                            size: wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format: wgpu::TextureFormat::Rgba8Unorm,
                            usage: wgpu::TextureUsages::TEXTURE_BINDING,
                            view_formats: &[],
                        },
                        wgpu::util::TextureDataOrder::LayerMajor,
                        image.as_raw(),
                    );
                    let vue = texture.create_view(&Default::default());
                    (texture, vue)
                })
                .1,
        )
    }
}

impl std::fmt::Debug for Maillage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Maillage({} sommets, {} triangles)", self.sommets.len(), self.nb_triangles())
    }
}

/// Valeur d'un port `Geometrie` : un maillage partagé et ses instances.
pub struct Geometrie {
    pub maillage: Rc<Maillage>,
    pub instances: Vec<Instance>,
    /// Matériau posé par le nœud `geometrie.materiau` (le rendu 3D en a un par défaut).
    pub materiau: Option<Rc<Materiau>>,
    /// Lumière portée par un nœud `geometrie.lumiere` (maillage vide, aucune instance).
    pub lumiere: Option<Lumiere>,
    gpu_instances: OnceCell<wgpu::Buffer>,
}

impl Geometrie {
    /// Un maillage, une instance d'identité blanche.
    pub fn depuis_maillage(maillage: Maillage) -> Self {
        Self::avec_instances(Rc::new(maillage), vec![Instance::identite()])
    }

    pub fn avec_instances(maillage: Rc<Maillage>, instances: Vec<Instance>) -> Self {
        Self { maillage, instances, materiau: None, lumiere: None, gpu_instances: OnceCell::new() }
    }

    /// Reprend le matériau et la lumière de `autre` (pour les nœuds qui refont les instances).
    pub fn heritant_de(mut self, autre: &Geometrie) -> Self {
        self.materiau = autre.materiau.clone();
        self.lumiere = autre.lumiere;
        self
    }

    /// Une lumière : aucun sommet, aucune instance.
    pub fn depuis_lumiere(lumiere: Lumiere) -> Self {
        let mut g = Self::avec_instances(Rc::new(Maillage::new(Vec::new(), Vec::new())), Vec::new());
        g.lumiere = Some(lumiere);
        g
    }

    /// Même géométrie, autre matériau.
    pub fn avec_materiau(&self, materiau: Materiau) -> Self {
        let mut g = Self::avec_instances(self.maillage.clone(), self.instances.clone());
        g.materiau = Some(Rc::new(materiau));
        g.lumiere = self.lumiere;
        g
    }

    /// Même maillage (sommets et tampons partagés), autres instances.
    pub fn avec_autres_instances(&self, instances: Vec<Instance>) -> Self {
        Self::avec_instances(self.maillage.clone(), instances).heritant_de(self)
    }

    pub fn nb_sommets(&self) -> usize {
        self.maillage.sommets.len()
    }

    pub fn nb_instances(&self) -> usize {
        self.instances.len()
    }

    /// Tampon GPU des instances, créé à la première demande.
    pub fn tampon_instances(&self, device: &wgpu::Device) -> &wgpu::Buffer {
        self.gpu_instances.get_or_init(|| {
            let vide = [Instance::identite()];
            let octets: &[Instance] = if self.instances.is_empty() { &vide } else { &self.instances };
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("projekt.instances"),
                contents: bytemuck::cast_slice(octets),
                usage: wgpu::BufferUsages::VERTEX,
            })
        })
    }

    /// Sphère englobante (centre, rayon) de toutes les instances ; `None` si vide.
    pub fn sphere_englobante(&self) -> Option<([f32; 3], f32)> {
        let (mn, mx) = self.maillage.bornes()?;
        let coins: Vec<[f32; 3]> = (0..8)
            .map(|k| [if k & 1 == 0 { mn[0] } else { mx[0] }, if k & 2 == 0 { mn[1] } else { mx[1] }, if k & 4 == 0 { mn[2] } else { mx[2] }])
            .collect();
        let (mut bmin, mut bmax) = ([f32::MAX; 3], [f32::MIN; 3]);
        // Au plus quelques milliers d'instances échantillonnées : assez pour cadrer l'aperçu.
        let pas = (self.instances.len() / 4096).max(1);
        for i in self.instances.iter().step_by(pas) {
            for c in &coins {
                let p = transformer_point(&i.matrice, *c);
                for k in 0..3 {
                    bmin[k] = bmin[k].min(p[k]);
                    bmax[k] = bmax[k].max(p[k]);
                }
            }
        }
        if bmin[0] > bmax[0] {
            return None;
        }
        let centre = [(bmin[0] + bmax[0]) / 2.0, (bmin[1] + bmax[1]) / 2.0, (bmin[2] + bmax[2]) / 2.0];
        let rayon = ((bmax[0] - bmin[0]).powi(2) + (bmax[1] - bmin[1]).powi(2) + (bmax[2] - bmin[2]).powi(2)).sqrt() / 2.0;
        Some((centre, rayon))
    }

    /// Cuit les instances dans les sommets : un seul maillage où chaque instance est copiée,
    /// matrice appliquée (la couleur des instances n'est pas conservée).
    pub fn cuire(&self) -> Result<Maillage, String> {
        let m = &*self.maillage;
        if m.sommets.len().saturating_mul(self.instances.len()) > SOMMETS_MAX {
            return Err(format!("trop de sommets à fusionner (plus de {SOMMETS_MAX})"));
        }
        let mut sommets = Vec::with_capacity(m.sommets.len() * self.instances.len());
        let mut indices = Vec::with_capacity(m.indices.len() * self.instances.len());
        for i in &self.instances {
            let base = sommets.len() as u32;
            let cof = cofacteurs(&i.matrice);
            sommets.extend(m.sommets.iter().map(|s| Sommet {
                position: transformer_point(&i.matrice, s.position),
                normale: normaliser(appliquer3(&cof, s.normale)),
                uv: s.uv,
            }));
            let retourne = determinant3(&i.matrice) < 0.0;
            for t in m.indices.chunks_exact(3) {
                // Un miroir (déterminant négatif) inverse l'orientation des faces.
                let (a, b, c) = (base + t[0], base + t[1], base + t[2]);
                indices.extend(if retourne { [a, c, b] } else { [a, b, c] });
            }
        }
        Ok(Maillage::new(sommets, indices).avec_texture(m.texture.clone()))
    }
}

impl PartialEq for Geometrie {
    fn eq(&self, autre: &Self) -> bool {
        Rc::ptr_eq(&self.maillage, &autre.maillage) && self.instances == autre.instances
    }
}

impl std::fmt::Debug for Geometrie {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Geometrie({:?}, {} instances)", self.maillage, self.instances.len())
    }
}

// ---------------------------------------------------------------------------------------------
// Matrices (colonnes : m[colonne][ligne], comme `mat4x4<f32>`)

/// Matrice de modèle : échelle, puis rotation (X, puis Y, puis Z ; degrés), puis translation.
pub fn matrice_trs(position: [f32; 3], rotation_deg: [f32; 3], echelle: [f32; 3]) -> Mat4 {
    let rotation = multiplier(&rotation_z(rotation_deg[2]), &multiplier(&rotation_y(rotation_deg[1]), &rotation_x(rotation_deg[0])));
    let mut m = rotation;
    for (c, e) in echelle.iter().enumerate() {
        for l in 0..3 {
            m[c][l] *= e;
        }
    }
    m[3] = [position[0], position[1], position[2], 1.0];
    m
}

pub fn translation(p: [f32; 3]) -> Mat4 {
    let mut m = identite();
    m[3] = [p[0], p[1], p[2], 1.0];
    m
}

pub fn rotation_x(deg: f32) -> Mat4 {
    let (s, c) = deg.to_radians().sin_cos();
    [[1.0, 0.0, 0.0, 0.0], [0.0, c, s, 0.0], [0.0, -s, c, 0.0], [0.0, 0.0, 0.0, 1.0]]
}

pub fn rotation_y(deg: f32) -> Mat4 {
    let (s, c) = deg.to_radians().sin_cos();
    [[c, 0.0, -s, 0.0], [0.0, 1.0, 0.0, 0.0], [s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]]
}

pub fn rotation_z(deg: f32) -> Mat4 {
    let (s, c) = deg.to_radians().sin_cos();
    [[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]
}

pub fn echelle(e: [f32; 3]) -> Mat4 {
    [[e[0], 0.0, 0.0, 0.0], [0.0, e[1], 0.0, 0.0], [0.0, 0.0, e[2], 0.0], [0.0, 0.0, 0.0, 1.0]]
}

/// Image d'un point par la matrice.
pub fn transformer_point(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
    let mut r = [0.0; 3];
    for (l, v) in r.iter_mut().enumerate() {
        *v = m[0][l] * p[0] + m[1][l] * p[1] + m[2][l] * p[2] + m[3][l];
    }
    r
}

type Mat3 = [[f32; 3]; 3];

fn croix(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn colonne3(m: &Mat4, c: usize) -> [f32; 3] {
    [m[c][0], m[c][1], m[c][2]]
}

fn determinant3(m: &Mat4) -> f32 {
    let (a, b, c) = (colonne3(m, 0), colonne3(m, 1), colonne3(m, 2));
    let x = croix(b, c);
    a[0] * x[0] + a[1] * x[1] + a[2] * x[2]
}

/// Matrice des cofacteurs de la partie 3x3 (colonnes `b x c`, `c x a`, `a x b`) : elle
/// transforme correctement les normales, même avec une échelle non uniforme.
fn cofacteurs(m: &Mat4) -> Mat3 {
    let (a, b, c) = (colonne3(m, 0), colonne3(m, 1), colonne3(m, 2));
    [croix(b, c), croix(c, a), croix(a, b)]
}

fn appliquer3(m: &Mat3, v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2],
        m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2],
        m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2],
    ]
}

fn normaliser(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 1e-12 { [v[0] / n, v[1] / n, v[2] / n] } else { [0.0, 1.0, 0.0] }
}

/// Recalcule des normales lissées (somme des normales de face pondérées par l'aire).
pub fn calculer_normales(sommets: &mut [Sommet], indices: &[u32]) {
    let mut somme = vec![[0.0f32; 3]; sommets.len()];
    for t in indices.chunks_exact(3) {
        let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
        let (pa, pb, pc) = (sommets[a].position, sommets[b].position, sommets[c].position);
        let n = croix([pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]], [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]]);
        for i in [a, b, c] {
            for k in 0..3 {
                somme[i][k] += n[k];
            }
        }
    }
    for (s, n) in sommets.iter_mut().zip(somme) {
        s.normale = normaliser(n);
    }
}

/// Fusionne des géométries en un seul maillage cuit (instances appliquées). La texture n'est
/// gardée que si toutes les parties partagent la même.
pub fn fusionner(parties: &[&Geometrie]) -> Result<Geometrie, String> {
    let mut sommets: Vec<Sommet> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut textures: Vec<Option<Rc<ImageRgba>>> = Vec::new();
    for g in parties {
        let cuit = g.cuire()?;
        if sommets.len() + cuit.sommets.len() > SOMMETS_MAX {
            return Err(format!("trop de sommets à fusionner (plus de {SOMMETS_MAX})"));
        }
        let base = sommets.len() as u32;
        sommets.extend_from_slice(&cuit.sommets);
        indices.extend(cuit.indices.iter().map(|i| i + base));
        textures.push(cuit.texture.clone());
    }
    let texture = match textures.first() {
        Some(Some(t)) if textures.iter().all(|x| x.as_ref().is_some_and(|x| Rc::ptr_eq(x, t))) => Some(t.clone()),
        _ => None,
    };
    Ok(Geometrie::depuis_maillage(Maillage::new(sommets, indices).avec_texture(texture)))
}

// ---------------------------------------------------------------------------------------------
// Primitives

fn grille_indices(colonnes: u32, lignes: u32, base: u32, inverse: bool) -> Vec<u32> {
    let mut indices = Vec::with_capacity((colonnes * lignes * 6) as usize);
    for j in 0..lignes {
        for i in 0..colonnes {
            let a = base + j * (colonnes + 1) + i;
            let (b, c) = (a + 1, a + colonnes + 1);
            let d = c + 1;
            if inverse {
                indices.extend([a, b, c, b, d, c]);
            } else {
                indices.extend([a, c, b, b, c, d]);
            }
        }
    }
    indices
}

/// Sphère de rayon donné : `segments` méridiens (au moins 3), `anneaux` parallèles (au moins
/// 2). `(segments + 1) * (anneaux + 1)` sommets : la colonne de couture est dédoublée (u = 0
/// et u = 1) et chaque pôle porte un sommet par méridien, ce qui évite tout saut d'`uv`.
pub fn sphere(rayon: f32, segments: u32, anneaux: u32) -> Maillage {
    let (s, r) = (segments.max(3), anneaux.max(2));
    let mut sommets = Vec::with_capacity(((s + 1) * (r + 1)) as usize);
    for j in 0..=r {
        let phi = PI * j as f32 / r as f32;
        for i in 0..=s {
            let theta = TAU * i as f32 / s as f32;
            let n = [phi.sin() * theta.sin(), phi.cos(), phi.sin() * theta.cos()];
            sommets.push(Sommet { position: n.map(|v| v * rayon), normale: n, uv: [i as f32 / s as f32, j as f32 / r as f32] });
        }
    }
    let mut indices = Vec::new();
    for j in 0..r {
        for i in 0..s {
            let a = j * (s + 1) + i;
            let (b, c) = (a + 1, a + s + 1);
            let d = c + 1;
            if j != r - 1 {
                indices.extend([b, c, d]);
            }
            if j != 0 {
                indices.extend([a, c, b]);
            }
        }
    }
    Maillage::new(sommets, indices)
}

/// Plan sur XZ (normale +Y), centré, subdivisé en `colonnes` x `lignes` cases.
pub fn plan(largeur: f32, profondeur: f32, colonnes: u32, lignes: u32) -> Maillage {
    let (c, l) = (colonnes.max(1), lignes.max(1));
    let mut sommets = Vec::with_capacity(((c + 1) * (l + 1)) as usize);
    for j in 0..=l {
        for i in 0..=c {
            let (u, v) = (i as f32 / c as f32, j as f32 / l as f32);
            sommets.push(Sommet { position: [(u - 0.5) * largeur, 0.0, (v - 0.5) * profondeur], normale: [0.0, 1.0, 0.0], uv: [u, v] });
        }
    }
    Maillage::new(sommets, grille_indices(c, l, 0, false))
}

/// Cube centré de côtés `taille` (x, y, z), chaque face subdivisée `subdivisions` fois par
/// côté : `6 * (subdivisions + 1)^2` sommets (les arêtes ont des normales franches).
pub fn cube(taille: [f32; 3], subdivisions: u32) -> Maillage {
    let n = subdivisions.max(1);
    // (normale, axe u, axe v) avec v x u = normale ; u vers la droite, v vers le bas de l'image.
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]),
    ];
    let mut sommets = Vec::new();
    let mut indices = Vec::new();
    for (normale, u, v) in faces {
        let base = sommets.len() as u32;
        for j in 0..=n {
            for i in 0..=n {
                let (fu, fv) = (i as f32 / n as f32, j as f32 / n as f32);
                let p: [f32; 3] = std::array::from_fn(|k| (normale[k] * 0.5 + (fu - 0.5) * u[k] + (fv - 0.5) * v[k]) * taille[k]);
                sommets.push(Sommet { position: p, normale, uv: [fu, fv] });
            }
        }
        indices.extend(grille_indices(n, n, base, false));
    }
    Maillage::new(sommets, indices)
}

/// Tore d'axe Y : `rayon` du cercle central, `rayon_tube` de la section. `segments` autour de
/// l'axe, `sections` autour du tube ; `(segments + 1) * (sections + 1)` sommets, couture
/// dédoublée dans les deux sens.
pub fn tore(rayon: f32, rayon_tube: f32, segments: u32, sections: u32) -> Maillage {
    let (m, s) = (segments.max(3), sections.max(3));
    let mut sommets = Vec::with_capacity(((m + 1) * (s + 1)) as usize);
    for j in 0..=s {
        let phi = TAU * j as f32 / s as f32;
        for i in 0..=m {
            let theta = TAU * i as f32 / m as f32;
            let e = [theta.sin(), 0.0, theta.cos()];
            let n = [phi.cos() * e[0], phi.sin(), phi.cos() * e[2]];
            let position = [e[0] * rayon + n[0] * rayon_tube, n[1] * rayon_tube, e[2] * rayon + n[2] * rayon_tube];
            sommets.push(Sommet { position, normale: n, uv: [i as f32 / m as f32, j as f32 / s as f32] });
        }
    }
    Maillage::new(sommets, grille_indices(m, s, 0, true))
}

/// Cylindre d'axe Y centré : `segments` autour, `hauteurs` subdivisions en hauteur, bouchons
/// optionnels (disques avec leur propre normale et une `uv` circulaire).
pub fn cylindre(rayon: f32, hauteur: f32, segments: u32, hauteurs: u32, bouchons: bool) -> Maillage {
    let (s, h) = (segments.max(3), hauteurs.max(1));
    let mut sommets = Vec::new();
    for j in 0..=h {
        let y = hauteur * (0.5 - j as f32 / h as f32);
        for i in 0..=s {
            let theta = TAU * i as f32 / s as f32;
            let n = [theta.sin(), 0.0, theta.cos()];
            sommets.push(Sommet { position: [n[0] * rayon, y, n[2] * rayon], normale: n, uv: [i as f32 / s as f32, j as f32 / h as f32] });
        }
    }
    let mut indices = grille_indices(s, h, 0, false);
    if bouchons {
        for haut in [true, false] {
            let (y, ny) = if haut { (hauteur / 2.0, 1.0) } else { (-hauteur / 2.0, -1.0) };
            let centre = sommets.len() as u32;
            sommets.push(Sommet { position: [0.0, y, 0.0], normale: [0.0, ny, 0.0], uv: [0.5, 0.5] });
            for i in 0..=s {
                let theta = TAU * i as f32 / s as f32;
                let (sn, cs) = (theta.sin(), theta.cos());
                sommets.push(Sommet { position: [sn * rayon, y, cs * rayon], normale: [0.0, ny, 0.0], uv: [0.5 + 0.5 * sn, 0.5 + 0.5 * cs * -ny] });
            }
            for i in 0..s {
                let (a, b) = (centre + 1 + i, centre + 2 + i);
                indices.extend(if haut { [centre, a, b] } else { [centre, b, a] });
            }
        }
    }
    Maillage::new(sommets, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bien_orientee(m: &Maillage) {
        let mut verifiees = 0;
        for t in m.indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.sommets[i as usize]);
            let n = croix(
                [b.position[0] - a.position[0], b.position[1] - a.position[1], b.position[2] - a.position[2]],
                [c.position[0] - a.position[0], c.position[1] - a.position[1], c.position[2] - a.position[2]],
            );
            let aire = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if aire < 1e-9 {
                continue;
            }
            let moyenne: [f32; 3] = std::array::from_fn(|k| a.normale[k] + b.normale[k] + c.normale[k]);
            let d = n[0] * moyenne[0] + n[1] * moyenne[1] + n[2] * moyenne[2];
            assert!(d > 0.0, "triangle {t:?} orienté vers l'intérieur");
            verifiees += 1;
        }
        assert!(verifiees > 0);
    }

    fn normales_unitaires(m: &Maillage) {
        for s in &m.sommets {
            let n = s.normale;
            assert!(((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() - 1.0).abs() < 1e-4, "{n:?}");
        }
    }

    fn indices_valides(m: &Maillage) {
        assert_eq!(m.indices.len() % 3, 0);
        assert!(m.indices.iter().all(|&i| (i as usize) < m.sommets.len()));
    }

    #[test]
    fn la_sphere_a_le_bon_nombre_de_sommets_et_des_normales_sortantes() {
        let m = sphere(2.0, 16, 8);
        assert_eq!(m.sommets.len(), 17 * 9);
        indices_valides(&m);
        normales_unitaires(&m);
        bien_orientee(&m);
        for s in &m.sommets {
            let p = s.position;
            assert!(((p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - 2.0).abs() < 1e-4);
            // La normale est la direction radiale.
            for k in 0..3 {
                assert!((p[k] / 2.0 - s.normale[k]).abs() < 1e-4);
            }
        }
        // Triangles : 2 par case, moins un par case aux pôles.
        assert_eq!(m.nb_triangles(), 16 * 8 * 2 - 2 * 16);
    }

    #[test]
    fn la_sphere_n_a_pas_de_couture_d_uv() {
        let m = sphere(1.0, 12, 6);
        // Chaque rangée va de u = 0 à u = 1, par pas réguliers : aucun saut dans un triangle.
        for rang in 0..=6usize {
            let r = &m.sommets[rang * 13..(rang + 1) * 13];
            assert_eq!(r[0].uv[0], 0.0);
            assert_eq!(r[12].uv[0], 1.0);
            // Les deux bords de la couture sont au même endroit.
            for k in 0..3 {
                assert!((r[0].position[k] - r[12].position[k]).abs() < 1e-5);
            }
        }
        for t in m.indices.chunks_exact(3) {
            let us: Vec<f32> = t.iter().map(|&i| m.sommets[i as usize].uv[0]).collect();
            let ecart = us.iter().cloned().fold(f32::MIN, f32::max) - us.iter().cloned().fold(f32::MAX, f32::min);
            assert!(ecart < 0.5, "saut d'uv dans {t:?} : {us:?}");
        }
    }

    #[test]
    fn le_plan_subdivise_a_ses_sommets_et_sa_normale() {
        let m = plan(4.0, 2.0, 8, 4);
        assert_eq!(m.sommets.len(), 9 * 5);
        assert_eq!(m.nb_triangles(), 8 * 4 * 2);
        indices_valides(&m);
        normales_unitaires(&m);
        bien_orientee(&m);
        assert!(m.sommets.iter().all(|s| s.normale == [0.0, 1.0, 0.0] && s.position[1] == 0.0));
        let (mn, mx) = m.bornes().unwrap();
        assert_eq!((mn, mx), ([-2.0, 0.0, -1.0], [2.0, 0.0, 1.0]));
    }

    #[test]
    fn le_cube_a_vingt_quatre_sommets_et_des_normales_franches() {
        let m = cube([2.0, 2.0, 2.0], 1);
        assert_eq!(m.sommets.len(), 24);
        assert_eq!(m.nb_triangles(), 12);
        indices_valides(&m);
        normales_unitaires(&m);
        bien_orientee(&m);
        let (mn, mx) = m.bornes().unwrap();
        assert_eq!((mn, mx), ([-1.0; 3], [1.0; 3]));
        assert_eq!(cube([1.0; 3], 3).sommets.len(), 6 * 16);
    }

    #[test]
    fn le_tore_a_ses_sommets_et_son_rayon() {
        let m = tore(1.0, 0.25, 24, 12);
        assert_eq!(m.sommets.len(), 25 * 13);
        indices_valides(&m);
        normales_unitaires(&m);
        bien_orientee(&m);
        let (mn, mx) = m.bornes().unwrap();
        assert!((mx[0] - 1.25).abs() < 1e-4 && (mn[1] + 0.25).abs() < 1e-4 && (mx[1] - 0.25).abs() < 1e-4);
    }

    #[test]
    fn le_cylindre_a_des_bouchons_optionnels() {
        let sans = cylindre(1.0, 2.0, 16, 2, false);
        assert_eq!(sans.sommets.len(), 17 * 3);
        assert_eq!(sans.nb_triangles(), 16 * 2 * 2);
        let avec = cylindre(1.0, 2.0, 16, 2, true);
        assert_eq!(avec.sommets.len(), 17 * 3 + 2 * 18);
        assert_eq!(avec.nb_triangles(), 16 * 2 * 2 + 2 * 16);
        for m in [&sans, &avec] {
            indices_valides(m);
            normales_unitaires(m);
            bien_orientee(m);
        }
        let (mn, mx) = avec.bornes().unwrap();
        assert!((mx[1] - 1.0).abs() < 1e-5 && (mn[1] + 1.0).abs() < 1e-5);
    }

    #[test]
    fn la_matrice_trs_applique_echelle_rotation_puis_position() {
        // Échelle 2 en X, rotation de 90 degrés autour de Z, translation (1, 0, 0).
        let m = matrice_trs([1.0, 0.0, 0.0], [0.0, 0.0, 90.0], [2.0, 1.0, 1.0]);
        let p = transformer_point(&m, [1.0, 0.0, 0.0]);
        assert!((p[0] - 1.0).abs() < 1e-5 && (p[1] - 2.0).abs() < 1e-5 && p[2].abs() < 1e-5, "{p:?}");
    }

    #[test]
    fn cuire_applique_les_instances_et_les_normales() {
        let g = Geometrie::depuis_maillage(sphere(1.0, 8, 4));
        let deux = g.avec_autres_instances(vec![
            Instance { matrice: translation([5.0, 0.0, 0.0]), couleur: [1.0; 4] },
            Instance { matrice: echelle([1.0, 3.0, 1.0]), couleur: [1.0; 4] },
        ]);
        let m = deux.cuire().unwrap();
        assert_eq!(m.sommets.len(), 2 * g.nb_sommets());
        normales_unitaires(&m);
        let (mn, mx) = m.bornes().unwrap();
        assert!((mx[0] - 6.0).abs() < 1e-4 && (mx[1] - 3.0).abs() < 1e-4 && (mn[1] + 3.0).abs() < 1e-4);
        // Échelle non uniforme : les normales restent orthogonales à la surface (ellipsoïde).
        for s in &m.sommets[g.nb_sommets()..] {
            let attendu = normaliser([s.position[0], s.position[1] / 9.0, s.position[2]]);
            for k in 0..3 {
                assert!((attendu[k] - s.normale[k]).abs() < 1e-3);
            }
        }
        bien_orientee(&m);
    }

    #[test]
    fn la_fusion_additionne_les_sommets_et_decale_les_indices() {
        let a = Geometrie::depuis_maillage(cube([1.0; 3], 1));
        let b = Geometrie::depuis_maillage(plan(1.0, 1.0, 2, 2));
        let f = fusionner(&[&a, &b]).unwrap();
        assert_eq!(f.nb_sommets(), 24 + 9);
        assert_eq!(f.maillage.nb_triangles(), 12 + 8);
        indices_valides(&f.maillage);
    }

    #[test]
    fn les_normales_lissees_d_un_plan_pointent_vers_le_haut() {
        let mut m = plan(1.0, 1.0, 3, 3);
        for s in &mut m.sommets {
            s.normale = [0.0; 3];
        }
        calculer_normales(&mut m.sommets, &m.indices);
        assert!(m.sommets.iter().all(|s| (s.normale[1] - 1.0).abs() < 1e-5));
    }

    #[test]
    fn les_aretes_sont_uniques() {
        let m = cube([1.0; 3], 1);
        // 12 triangles : 6 faces carrées de 4 côtés + 1 diagonale = 5 arêtes, sans mutualisation.
        assert_eq!(m.aretes().len() / 2, 6 * 5);
    }
}
