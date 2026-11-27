//! Textures wgpu des nœuds enregistrées auprès du renderer egui-wgpu (miniatures, visionneuse,
//! fenêtre de sortie). La texture d'un nœud est stable tant qu'il n'est pas recréé : on ne la
//! ré-enregistre que si le moteur en a changé.
//!
//! Les miniatures de l'éditeur ne montrent pas la texture pleine résolution : une pyramide de
//! réductions (sur le GPU, sans lecture vers le CPU) la ramène à une taille adaptée au zoom
//! (puissance de deux, au moins 1 pixel de texture par pixel d'écran), ce qui garde l'aperçu net
//! et sans scintillement à tous les zooms et allège l'échantillonnage. Chaque étape divise la
//! précédente par deux (filtre en boîte 2×2, exact) sauf la dernière, qui va à la taille cible :
//! la moyenne couvre ainsi toute la surface des pixels sources, même pour une source 4K.

use std::collections::HashMap;

use eframe::egui_wgpu::RenderState;
use egui::TextureId;
use projekt_engine::Engine;
use projekt_graph::{Graph, NodeId};

/// Format des miniatures réduites.
const FORMAT_MINIATURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Largeur minimale d'une miniature réduite (pixels).
const LARGEUR_MIN: u32 = 32;
/// Nombre d'appels de réduction après lequel une étape intermédiaire inutilisée
/// est libérée du pool.
const AGE_MAX_POOL: u64 = 120;
/// Échantillons maximaux par axe d'une étape. Une étape ne réduit jamais de plus de deux par axe
/// (voir [`etapes_reduction`]) : deux échantillons par axe couvrent exactement la boîte.
const ECHANTILLONS_MAX: u32 = 2;

const SHADER: &str = r#"
struct Reduction { pas: vec2<f32>, n: vec2<f32>, };
@group(0) @binding(0) var<uniform> r: Reduction;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var src: texture_2d<f32>;
struct Sortie { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex
fn vs(@builtin(vertex_index) i: u32) -> Sortie {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: Sortie;
    o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x, 1.0 - xy.y);
    return o;
}
@fragment
fn fs(in: Sortie) -> @location(0) vec4<f32> {
    var acc = vec4<f32>(0.0);
    for (var iy = 0u; iy < u32(r.n.y); iy = iy + 1u) {
        for (var ix = 0u; ix < u32(r.n.x); ix = ix + 1u) {
            let d = (vec2<f32>(f32(ix), f32(iy)) + vec2<f32>(0.5)) / r.n - vec2<f32>(0.5);
            acc = acc + textureSampleLevel(src, smp, in.uv + d * r.pas, 0.0);
        }
    }
    return acc / (r.n.x * r.n.y);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Reduction {
    /// Taille d'un pixel de la cible dans les coordonnées de la source (0..1).
    pas: [f32; 2],
    /// Échantillons par axe.
    n: [f32; 2],
}

struct Reducteur {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl Reducteur {
    fn new(device: &wgpu::Device) -> Self {
        let entree = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("projekt.miniature"),
            entries: &[
                entree(
                    0,
                    wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                ),
                entree(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entree(
                    2,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("projekt.miniature"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("projekt.miniature"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("projekt.miniature"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: FORMAT_MINIATURE, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self { pipeline, layout, sampler }
    }
}

/// Miniature réduite d'un nœud.
struct Miniature {
    /// Texture du moteur dont elle est issue (change si le moteur la recrée).
    source: wgpu::Texture,
    cible: wgpu::Texture,
    vue_cible: wgpu::TextureView,
    /// Liaison de la première étape (lecture de la texture du moteur), réutilisée tant que la
    /// source et la taille de la première étape ne changent pas.
    liaison: Option<LiaisonSource>,
    id: TextureId,
}

/// Liaison (tampon uniforme et bind group) de la première étape d'une pyramide.
struct LiaisonSource {
    source: wgpu::Texture,
    sortie: (u32, u32),
    groupe: wgpu::BindGroup,
}

/// Étape intermédiaire d'une pyramide, partagée entre les nœuds (les passes d'un même encodeur
/// s'exécutent dans l'ordre : une étape de même taille peut servir à plusieurs miniatures).
struct Intermediaire {
    vue: wgpu::TextureView,
    /// Liaisons lisant cette étape, par taille de l'étape suivante (tampon uniforme compris).
    liaisons: HashMap<(u32, u32), wgpu::BindGroup>,
    /// Numéro de la dernière réduction qui l'a utilisée (voir [`AGE_MAX_POOL`]).
    utilise: u64,
}

/// Pool des étapes intermédiaires, par taille : ni texture, ni tampon, ni bind group recréés
/// à chaque rafraîchissement des aperçus animés.
#[derive(Default)]
struct PoolReduction {
    etapes: HashMap<(u32, u32), Intermediaire>,
    /// Numéro de la réduction courante.
    appel: u64,
}

impl PoolReduction {
    /// Vue de l'étape intermédiaire de taille `taille` (créée au premier besoin).
    fn etape(&mut self, device: &wgpu::Device, taille: (u32, u32)) -> &mut Intermediaire {
        let appel = self.appel;
        let e = self.etapes.entry(taille).or_insert_with(|| {
            let t = texture_miniature(device, taille.0, taille.1);
            Intermediaire { vue: t.create_view(&wgpu::TextureViewDescriptor::default()), liaisons: HashMap::new(), utilise: appel }
        });
        e.utilise = appel;
        e
    }

    /// Libère les étapes inutilisées depuis [`AGE_MAX_POOL`] réductions.
    fn elaguer(&mut self) {
        let appel = self.appel;
        self.etapes.retain(|_, e| appel.saturating_sub(e.utilise) <= AGE_MAX_POOL);
    }
}

/// Texture d'une miniature (ou d'une étape intermédiaire) de `largeur` × `hauteur` pixels.
fn texture_miniature(device: &wgpu::Device, largeur: u32, hauteur: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("projekt.miniature"),
        size: wgpu::Extent3d { width: largeur, height: hauteur, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT_MINIATURE,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

/// Encode la pyramide de réductions de `source` (vue `vue`) vers la miniature `m` : une passe
/// par étape (voir [`etapes_reduction`]). Les étapes intermédiaires, leurs tampons et leurs
/// liaisons viennent du `pool` ; la liaison de la première étape est gardée dans la miniature.
fn encoder_pyramide(
    device: &wgpu::Device,
    r: &Reducteur,
    pool: &mut PoolReduction,
    encodeur: &mut wgpu::CommandEncoder,
    source: &wgpu::Texture,
    vue: &wgpu::TextureView,
    m: &mut Miniature,
) {
    let taille_source = (source.width(), source.height());
    let etapes = etapes_reduction(taille_source, (m.cible.width(), m.cible.height()));
    let derniere = etapes.len() - 1;
    let mut entree = taille_source;
    for (i, (w, h)) in etapes.into_iter().enumerate() {
        let liaison = if i == 0 {
            let valide = m.liaison.as_ref().is_some_and(|l| l.source == *source && l.sortie == (w, h));
            if !valide {
                let groupe = lier(device, r, taille_source, vue, (w, h));
                m.liaison = Some(LiaisonSource { source: source.clone(), sortie: (w, h), groupe });
            }
            m.liaison.as_ref().map(|l| l.groupe.clone()).expect("liaison de la première étape")
        } else {
            let e = pool.etape(device, entree);
            let vue_entree = e.vue.clone();
            e.liaisons.entry((w, h)).or_insert_with(|| lier(device, r, entree, &vue_entree, (w, h))).clone()
        };
        let vue_sortie = if i == derniere { m.vue_cible.clone() } else { pool.etape(device, (w, h)).vue.clone() };
        {
            let mut p = encodeur.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("projekt.miniature"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &vue_sortie,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            p.set_pipeline(&r.pipeline);
            p.set_bind_group(0, &liaison, &[]);
            p.draw(0..3, 0..1);
        }
        entree = (w, h);
    }
}

/// Liaison d'une étape : source de `source` (taille `(sl, sh)`) vers une cible de `(largeur, hauteur)`.
fn lier(
    device: &wgpu::Device,
    r: &Reducteur,
    (sl, sh): (u32, u32),
    vue: &wgpu::TextureView,
    (largeur, hauteur): (u32, u32),
) -> wgpu::BindGroup {
    use wgpu::util::DeviceExt;
    let n = |s: u32, c: u32| (s as f32 / c as f32).ceil().clamp(1.0, ECHANTILLONS_MAX as f32);
    let params = Reduction {
        pas: [1.0 / largeur as f32, 1.0 / hauteur as f32],
        n: [n(sl, largeur), n(sh, hauteur)],
    };
    let tampon = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("projekt.miniature"),
        contents: bytemuck::bytes_of(&params),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("projekt.miniature"),
        layout: &r.layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: tampon.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&r.sampler) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(vue) },
        ],
    })
}

#[derive(Default)]
pub struct Apercus {
    cache: HashMap<NodeId, (wgpu::Texture, TextureId)>,
    minis: HashMap<NodeId, Miniature>,
    reducteur: Option<Reducteur>,
    pool: PoolReduction,
}

/// Nœuds des `minis` qui ne sont pas dans `visibles` : leurs miniatures sont à libérer.
fn hors_de_vue(minis: impl Iterator<Item = NodeId>, visibles: &[NodeId]) -> Vec<NodeId> {
    minis.filter(|n| !visibles.contains(n)).collect()
}

/// Tailles des étapes d'une réduction de `source` vers `cible` (en pixels, `(largeur, hauteur)`),
/// la cible comprise et la source exclue. Tant que la cible tient deux fois dans la taille
/// courante, on divise par deux (demi-réduction exacte en 2×2) ; la dernière étape va à la cible,
/// avec un facteur strictement inférieur à deux.
pub fn etapes_reduction(source: (u32, u32), cible: (u32, u32)) -> Vec<(u32, u32)> {
    let (mut w, mut h) = source;
    let mut etapes = Vec::new();
    while w >= 2 * cible.0 && h >= 2 * cible.1 {
        (w, h) = (w / 2, h / 2);
        etapes.push((w, h));
    }
    etapes.push(cible);
    etapes
}

/// Largeur de la miniature réduite pour un affichage de `px` pixels d'écran sur une source de
/// `source` pixels de large : puissance de deux, ou `None` si la source suffit (pas de gain).
pub fn largeur_miniature(px: f32, source: u32) -> Option<u32> {
    let voulue = (px.max(1.0).ceil() as u32).next_power_of_two().max(LARGEUR_MIN);
    (voulue.saturating_mul(4) < source.saturating_mul(3)).then_some(voulue)
}

impl Apercus {
    pub fn id(&self, n: NodeId) -> Option<TextureId> {
        self.cache.get(&n).map(|(_, id)| *id)
    }

    /// Texture à montrer dans une miniature de l'éditeur : la version réduite si elle existe,
    /// sinon la texture du nœud.
    pub fn id_miniature(&self, n: NodeId) -> Option<TextureId> {
        self.minis.get(&n).map(|m| m.id).or_else(|| self.id(n))
    }

    pub fn mettre_a_jour(&mut self, moteur: &Engine, graphe: &Graph, rs: &RenderState) {
        let mut renderer = rs.renderer.write();
        // Nœuds supprimés (ou sans texture) : texture pleine et miniature libérées.
        let a_retirer: Vec<NodeId> = self
            .cache
            .keys()
            .chain(self.minis.keys())
            .filter(|n| graphe.node(**n).is_none() || moteur.texture(**n).is_none())
            .copied()
            .collect();
        for n in a_retirer {
            if let Some((_, id)) = self.cache.remove(&n) {
                renderer.free_texture(&id);
            }
            if let Some(m) = self.minis.remove(&n) {
                renderer.free_texture(&m.id);
            }
        }
        for node in graphe.nodes() {
            let (Some(tex), Some(vue)) = (moteur.texture(node.id), moteur.texture_view(node.id)) else { continue };
            match self.cache.get_mut(&node.id) {
                Some((t, id)) => {
                    if *t != *tex {
                        renderer.update_egui_texture_from_wgpu_texture(&rs.device, vue, wgpu::FilterMode::Linear, *id);
                        *t = tex.clone();
                    }
                }
                None => {
                    let id = renderer.register_native_texture(&rs.device, vue, wgpu::FilterMode::Linear);
                    self.cache.insert(node.id, (tex.clone(), id));
                }
            }
        }
    }

    /// Réduit les textures des `noeuds` (affichés en miniature de `px` pixels d'écran de large)
    /// vers des textures de taille adaptée. Une seule soumission GPU, aucune lecture CPU.
    /// Seules les miniatures de `rafraichir` sont recalculées (les autres gardent leur dernière
    /// image, sauf si elles n'existent pas encore). Un nœud dont la source est déjà assez petite
    /// n'a pas de miniature réduite.
    /// Les miniatures des nœuds absents de `noeuds` (hors de vue) sont libérées : à leur
    /// réapparition, elles sont recréées depuis le contenu courant.
    pub fn reduire(&mut self, moteur: &mut Engine, rs: &RenderState, noeuds: &[NodeId], rafraichir: &[NodeId], px: f32) {
        let device = &rs.device;
        let reducteur = self.reducteur.get_or_insert_with(|| Reducteur::new(device));
        self.pool.appel += 1;
        let mut encodeur = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("projekt.miniatures") });
        let mut image_gpu = moteur.commencer_mesure_apercus(&mut encodeur);
        let mut renderer = rs.renderer.write();
        for n in hors_de_vue(self.minis.keys().copied(), noeuds) {
            if let Some(m) = self.minis.remove(&n) {
                renderer.free_texture(&m.id);
            }
        }
        let mut passes = 0;
        for &n in noeuds {
            let (Some(source), Some(vue)) = (moteur.texture(n), moteur.texture_view(n)) else { continue };
            let (sl, sh) = (source.width(), source.height());
            let Some(largeur) = largeur_miniature(px, sl) else {
                if let Some(m) = self.minis.remove(&n) {
                    renderer.free_texture(&m.id);
                }
                continue;
            };
            let hauteur = ((largeur as f32 * sh as f32 / sl as f32).round() as u32).max(1);
            let a_jour = !rafraichir.contains(&n)
                && self.minis.get(&n).is_some_and(|m| m.cible.width() == largeur && m.cible.height() == hauteur && m.source == *source);
            if a_jour {
                continue;
            }
            let a_creer = self.minis.get(&n).is_none_or(|m| m.cible.width() != largeur || m.cible.height() != hauteur);
            if a_creer {
                let cible = texture_miniature(device, largeur, hauteur);
                let vue_cible = cible.create_view(&wgpu::TextureViewDescriptor::default());
                let id = match self.minis.get(&n) {
                    Some(m) => {
                        renderer.update_egui_texture_from_wgpu_texture(device, &vue_cible, wgpu::FilterMode::Linear, m.id);
                        m.id
                    }
                    None => renderer.register_native_texture(device, &vue_cible, wgpu::FilterMode::Linear),
                };
                self.minis.insert(n, Miniature { source: source.clone(), cible, vue_cible, liaison: None, id });
            }
            let Some(m) = self.minis.get_mut(&n) else { continue };
            m.source = source.clone();
            encoder_pyramide(device, reducteur, &mut self.pool, &mut encodeur, source, vue, m);
            passes += 1;
        }
        if passes == 0 {
            return;
        }
        self.pool.elaguer();
        if let Some(image) = image_gpu.as_ref() {
            moteur.terminer_mesure_apercus(image, &mut encodeur);
        }
        rs.queue.submit(Some(encodeur.finish()));
        if let Some(image) = image_gpu.take() {
            moteur.soumis_mesure_apercus(image);
        }
    }

    pub fn vider(&mut self, rs: &RenderState) {
        let mut renderer = rs.renderer.write();
        for (_, (_, id)) in self.cache.drain() {
            renderer.free_texture(&id);
        }
        for (_, m) in self.minis.drain() {
            renderer.free_texture(&m.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_miniature_reduite_suit_le_zoom_par_puissances_de_deux() {
        // 168 px d'écran sur une source 1920 : 256 ; zoom 0,5 : 128 ; zoom 3 : 512.
        assert_eq!(largeur_miniature(168.0, 1920), Some(256));
        assert_eq!(largeur_miniature(84.0, 1920), Some(128));
        assert_eq!(largeur_miniature(504.0, 1920), Some(512));
        // Source déjà petite : pas de réduction.
        assert_eq!(largeur_miniature(168.0, 256), None);
        assert_eq!(largeur_miniature(10.0, 1920), Some(LARGEUR_MIN));
    }

    #[test]
    fn la_reduction_passe_par_des_demi_reductions() {
        // 1920x1080 vers 256x144 : deux demi-réductions exactes, puis l'étape finale (facteur 1,875).
        assert_eq!(etapes_reduction((1920, 1080), (256, 144)), vec![(960, 540), (480, 270), (256, 144)]);
        // 4K vers 128 px : la source n'est jamais réduite de plus de deux par étape.
        let etapes = etapes_reduction((3840, 2160), (128, 72));
        assert_eq!(etapes.last(), Some(&(128, 72)));
        let mut precedente = (3840, 2160);
        for (w, h) in &etapes {
            assert!(precedente.0 < 2 * w + 2 && precedente.1 < 2 * h + 2, "étape trop grande : {precedente:?} vers {w}x{h}");
            precedente = (*w, *h);
        }
        // Une cible déjà atteinte en une étape ne demande aucune demi-réduction.
        assert_eq!(etapes_reduction((300, 200), (256, 171)), vec![(256, 171)]);
    }

    #[test]
    fn les_miniatures_hors_de_vue_sont_a_liberer() {
        let (a, b, c) = (NodeId(1), NodeId(2), NodeId(3));
        assert_eq!(hors_de_vue([a, b, c].into_iter(), &[b]), vec![a, c]);
        assert!(hors_de_vue([a].into_iter(), &[a]).is_empty(), "une miniature visible est gardée");
        assert_eq!(hors_de_vue([a].into_iter(), &[]), vec![a], "rien de visible : tout est libéré");
    }
}
