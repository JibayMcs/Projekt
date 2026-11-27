//! Évaluation du graphe et rendu wgpu de Projekt.
//!
//! [`Engine`] évalue un [`Graph`] image par image : les nœuds nécessaires aux sorties
//! demandées sont calculés dans l'ordre topologique, et seuls ceux dont les paramètres ou
//! les entrées ont changé (ou qui dépendent du temps) sont recalculés. Chaque nœud Texture
//! possède une texture `Rgba16Float` tirée d'un pool et conservée tant qu'il n'est pas
//! sale. Un shader invalide n'arrête jamais le rendu : l'erreur est portée par le nœud,
//! qui garde sa dernière image valide.

mod headless;
mod shaders;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use projekt_graph::{Graph, GraphError, NodeId, ParamValue, registry};

pub use headless::{Headless, VARIABLE_BACKEND, backends, backends_depuis, creer_headless};

/// Format des textures des nœuds.
pub const FORMAT_TEXTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Résolution par défaut des textures.
pub const RESOLUTION_DEFAUT: (u32, u32) = (1280, 720);

/// Erreur du moteur (le rendu d'un shader invalide n'en est pas une : voir [`Engine::erreur`]).
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("graphe invalide : {0}")]
    Graphe(#[from] GraphError),
    #[error("aucun adaptateur GPU disponible : {0}")]
    Adaptateur(String),
    #[error("création du périphérique GPU impossible : {0}")]
    Peripherique(String),
    #[error("le nœud {0:?} n'a pas de texture (pas encore évalué, ou pas un nœud Texture)")]
    PasDeTexture(NodeId),
    #[error("lecture GPU impossible : {0}")]
    Lecture(String),
}

/// Ce qu'une évaluation a fait.
#[derive(Debug, Clone, Default)]
pub struct EvalReport {
    /// Nœuds recalculés pendant cette évaluation, dans l'ordre d'exécution.
    pub recalcules: Vec<NodeId>,
    /// Nœuds évalués mais réutilisés tels quels.
    pub reutilises: Vec<NodeId>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniformes {
    p: [f32; 4],
    q: [f32; 4],
}

struct ShaderCompile {
    pipeline: wgpu::RenderPipeline,
}

#[derive(Default)]
struct EtatNoeud {
    kind: String,
    signature: u64,
    temps: f32,
    /// Incrémenté à chaque nouveau résultat : les dépendants s'en servent pour détecter un changement.
    version: u64,
    texture: Option<wgpu::Texture>,
    vue: Option<wgpu::TextureView>,
    uniformes: Option<wgpu::Buffer>,
    valeur: Option<f32>,
    /// Pour `sortie.ecran` : le nœud dont la texture est relayée.
    source: Option<NodeId>,
    erreur: Option<String>,
    duree: Option<Duration>,
    /// Dernier pipeline compilé avec succès.
    shader: Option<ShaderCompile>,
    /// Code du shader déjà tenté (réussi ou non), pour ne compiler qu'à la modification.
    code_tente: Option<String>,
}

/// Moteur de rendu : possède (ou partage) un device wgpu et l'état d'évaluation.
pub struct Engine {
    device: wgpu::Device,
    queue: wgpu::Queue,
    resolution: (u32, u32),
    pool: Vec<wgpu::Texture>,
    textures_creees: usize,
    etats: BTreeMap<NodeId, EtatNoeud>,
    sampler: wgpu::Sampler,
    layout_liaison: wgpu::BindGroupLayout,
    layout_pipeline: wgpu::PipelineLayout,
    vide: wgpu::TextureView,
    pipe_bruit: wgpu::RenderPipeline,
    pipe_mix: wgpu::RenderPipeline,
}

impl Engine {
    /// Moteur sur un device et une queue fournis par l'appelant (partagés avec l'interface).
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let entree = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let texture_ty = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout_liaison = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("projekt.liaison"),
            entries: &[
                entree(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entree(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entree(2, texture_ty),
                entree(3, texture_ty),
            ],
        });
        let layout_pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("projekt.pipeline"),
            bind_group_layouts: &[Some(&layout_liaison)],
            immediate_size: 0,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("projekt.sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let vide = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.vide"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT_TEXTURE,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let construire = |nom: &str, fs: &str| {
            let src = format!("{}{}", shaders::COMMUN, fs);
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(nom),
                source: wgpu::ShaderSource::Wgsl(src.into()),
            });
            pipeline_plein_ecran(&device, &layout_pipeline, &module, nom)
        };
        let pipe_bruit = construire("projekt.bruit", shaders::BRUIT);
        let pipe_mix = construire("projekt.mix", shaders::MIX);
        Self {
            device,
            queue,
            resolution: RESOLUTION_DEFAUT,
            pool: vec![],
            textures_creees: 0,
            etats: BTreeMap::new(),
            sampler,
            layout_liaison,
            layout_pipeline,
            vide,
            pipe_bruit,
            pipe_mix,
        }
    }

    /// Moteur autonome avec son propre adaptateur (tests, export hors ligne), créé par
    /// [`creer_headless`] : même backend que la CLI (`PROJEKT_BACKEND`).
    pub fn new_headless() -> Result<Self, EngineError> {
        let h = creer_headless()?;
        Ok(Self::new(h.device, h.queue))
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn resolution(&self) -> (u32, u32) {
        self.resolution
    }

    /// Change la résolution des textures : tout est recalculé à la prochaine évaluation.
    pub fn set_resolution(&mut self, largeur: u32, hauteur: u32) {
        let r = (largeur.max(1), hauteur.max(1));
        if r != self.resolution {
            self.resolution = r;
            self.etats.clear();
            self.pool.clear();
        }
    }

    /// Nombre de textures de nœud créées depuis le début (pour vérifier la réutilisation).
    pub fn textures_creees(&self) -> usize {
        self.textures_creees
    }

    /// Textures libres dans le pool.
    pub fn textures_libres(&self) -> usize {
        self.pool.len()
    }

    /// Texture de sortie d'un nœud (suit `sortie.ecran` jusqu'à sa source).
    pub fn texture_view(&self, node: NodeId) -> Option<&wgpu::TextureView> {
        let etat = self.etats.get(&node)?;
        match etat.source {
            Some(s) => self.texture_view(s),
            None => etat.vue.as_ref(),
        }
    }

    pub fn texture(&self, node: NodeId) -> Option<&wgpu::Texture> {
        let etat = self.etats.get(&node)?;
        match etat.source {
            Some(s) => self.texture(s),
            None => etat.texture.as_ref(),
        }
    }

    /// Dernière erreur du nœud (compilation du shader), lisible, ou `None`.
    pub fn erreur(&self, node: NodeId) -> Option<&str> {
        self.etats.get(&node)?.erreur.as_deref()
    }

    /// Durée CPU du dernier recalcul du nœud (encodage et soumission).
    pub fn temps_calcul(&self, node: NodeId) -> Option<Duration> {
        self.etats.get(&node)?.duree
    }

    /// Valeur scalaire d'un nœud Valeur (ex. `valeur.lfo`).
    pub fn valeur(&self, node: NodeId) -> Option<f32> {
        self.etats.get(&node)?.valeur
    }

    fn prendre_texture(&mut self) -> wgpu::Texture {
        if let Some(t) = self.pool.pop() {
            return t;
        }
        self.textures_creees += 1;
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("projekt.noeud"),
            size: wgpu::Extent3d { width: self.resolution.0, height: self.resolution.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT_TEXTURE,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    /// Évalue les nœuds nécessaires aux `sorties` pour l'instant `temps` (secondes).
    pub fn evaluate(&mut self, graph: &Graph, temps: f32, sorties: &[NodeId]) -> Result<EvalReport, EngineError> {
        let ordre = graph.evaluation_order(sorties)?;

        // Nœuds disparus du graphe (ou changés de type) : leur texture retourne au pool.
        let a_retirer: Vec<NodeId> = self
            .etats
            .iter()
            .filter(|(id, e)| graph.node(**id).is_none_or(|n| n.kind != e.kind))
            .map(|(id, _)| *id)
            .collect();
        for id in a_retirer {
            if let Some(e) = self.etats.remove(&id)
                && let Some(t) = e.texture
            {
                self.pool.push(t);
            }
        }

        let mut rapport = EvalReport::default();
        let mut encodeur =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("projekt.image") });

        for id in ordre {
            let noeud = graph.node(id).expect("nœud de l'ordre topologique");
            let entrees: BTreeMap<String, NodeId> = graph
                .links()
                .filter(|l| l.to.node == id)
                .map(|l| (l.to.port.clone(), l.from.node))
                .collect();
            let param = |nom: &str| -> ParamValue {
                noeud.params.get(nom).cloned().unwrap_or_else(|| {
                    registry()
                        .get(&noeud.kind)
                        .and_then(|k| k.parametre(nom))
                        .map(|p| p.defaut.clone())
                        .unwrap_or(ParamValue::Float(0.0))
                })
            };

            // Signature : type, paramètres, liens entrants et version de chaque amont.
            let mut h = DefaultHasher::new();
            noeud.kind.hash(&mut h);
            format!("{:?}", noeud.params).hash(&mut h);
            for (port, src) in &entrees {
                port.hash(&mut h);
                src.hash(&mut h);
                self.etats.get(src).map_or(0, |e| e.version).hash(&mut h);
            }
            let signature = h.finish();

            let temporel = match noeud.kind.as_str() {
                "texture.bruit" => float(&param("vitesse")) != 0.0,
                "valeur.lfo" => true,
                "texture.shader" => matches!(param("code"), ParamValue::Texte(ref c) if shaders::utilise_le_temps(c)),
                _ => false,
            };

            let (sig_precedente, temps_precedent, existe) =
                self.etats.get(&id).map_or((0, 0.0, false), |e| (e.signature, e.temps, true));
            let sale = !existe || sig_precedente != signature || (temporel && temps_precedent != temps);
            if !sale {
                rapport.reutilises.push(id);
                continue;
            }

            let debut = Instant::now();
            let vue_entree = |moteur: &Self, port: &str| -> wgpu::TextureView {
                entrees
                    .get(port)
                    .and_then(|s| moteur.texture_view(*s).cloned())
                    .unwrap_or_else(|| moteur.vide.clone())
            };

            // Entrées obligatoires sans lien : tolérées à l'édition, signalées ici sur le nœud.
            let manquantes: Vec<&str> = registry()
                .get(&noeud.kind)
                .map(|k| {
                    k.entrees
                        .iter()
                        .filter(|p| !p.optionnel && !entrees.contains_key(&p.nom))
                        .map(|p| p.nom.as_str())
                        .collect()
                })
                .unwrap_or_default();

            let mut etat = self.etats.remove(&id).unwrap_or_default();
            etat.kind = noeud.kind.clone();
            let mut change = true;
            if !manquantes.is_empty() {
                let pluriel = if manquantes.len() > 1 { "s" } else { "" };
                etat.erreur = Some(format!("entrée{pluriel} non reliée{pluriel} : {}", manquantes.join(", ")));
                // Comme un shader en erreur : dernière image valide conservée. Pour sortie.ecran,
                // la dernière source est gardée, la sortie projecteur ne devient pas noire pendant
                // qu'on rebranche un lien en live ; rien ne change donc tant que l'entrée manque.
                change = false;
                if noeud.kind.starts_with("texture.") && etat.texture.is_none() {
                    self.assurer_texture(&mut etat);
                    passe(&mut encodeur, etat.vue.as_ref().unwrap(), Some(wgpu::Color::TRANSPARENT), None);
                    change = true;
                }
            } else {
                // Le shader gère lui-même son erreur de compilation (voir plus bas).
                if noeud.kind != "texture.shader" {
                    etat.erreur = None;
                }
                match noeud.kind.as_str() {
                    "texture.couleur" => {
                        let c = match param("couleur") {
                            ParamValue::Couleur(c) => c,
                            _ => [0.0, 0.0, 0.0, 1.0],
                        };
                        self.assurer_texture(&mut etat);
                        passe(
                            &mut encodeur,
                            etat.vue.as_ref().unwrap(),
                            Some(wgpu::Color { r: c[0] as f64, g: c[1] as f64, b: c[2] as f64, a: c[3] as f64 }),
                            None,
                        );
                    }
                    "texture.bruit" => {
                        let uni = Uniformes {
                            p: [
                                float(&param("echelle")),
                                temps * float(&param("vitesse")),
                                entier(&param("graine")) as f32,
                                0.0,
                            ],
                            q: [temps, 0.0, 0.0, 0.0],
                        };
                        let pipeline = self.pipe_bruit.clone();
                        let vide = self.vide.clone();
                        self.dessiner(&mut etat, &mut encodeur, &pipeline, uni, &vide, &vide);
                    }
                    "texture.mix" => {
                        let uni = Uniformes { p: [float(&param("facteur")), 0.0, 0.0, 0.0], q: [temps, 0.0, 0.0, 0.0] };
                        let (va, vb) = (vue_entree(self, "a"), vue_entree(self, "b"));
                        let pipeline = self.pipe_mix.clone();
                        self.dessiner(&mut etat, &mut encodeur, &pipeline, uni, &va, &vb);
                    }
                    "texture.shader" => {
                        let code = match param("code") {
                            ParamValue::Texte(c) => c,
                            _ => String::new(),
                        };
                        if etat.code_tente.as_deref() != Some(code.as_str()) {
                            etat.code_tente = Some(code.clone());
                            match self.compiler_shader(&code) {
                                Ok(pipeline) => {
                                    etat.shader = Some(ShaderCompile { pipeline });
                                    etat.erreur = None;
                                }
                                Err(message) => etat.erreur = Some(message),
                            }
                        }
                        // Code en erreur : dernière image valide conservée, rien n'est redessiné.
                        if etat.erreur.is_none() && etat.shader.is_some() {
                            let p = |n: &str| float(&param(n));
                            let uni = Uniformes { p: [p("p1"), p("p2"), p("p3"), p("p4")], q: [temps, 0.0, 0.0, 0.0] };
                            let (va, vb) = (vue_entree(self, "a"), vue_entree(self, "b"));
                            let pipeline = etat.shader.as_ref().unwrap().pipeline.clone();
                            self.dessiner(&mut etat, &mut encodeur, &pipeline, uni, &va, &vb);
                        } else {
                            // Les dépendants gardent leur résultat, sauf s'il n'y a encore aucune image.
                            change = etat.texture.is_none();
                            if change {
                                self.assurer_texture(&mut etat);
                                passe(&mut encodeur, etat.vue.as_ref().unwrap(), Some(wgpu::Color::TRANSPARENT), None);
                            }
                        }
                    }
                    "valeur.lfo" => {
                        let forme = entier(&param("forme"));
                        let (f, amp) = (float(&param("frequence")), float(&param("amplitude")));
                        let phase = (temps * f).rem_euclid(1.0);
                        let brut = match forme {
                            1 => 1.0 - 4.0 * (phase - 0.5).abs(),
                            2 => {
                                if phase < 0.5 {
                                    1.0
                                } else {
                                    -1.0
                                }
                            }
                            3 => 2.0 * phase - 1.0,
                            _ => (phase * std::f32::consts::TAU).sin(),
                        };
                        etat.valeur = Some(brut * amp);
                    }
                    "sortie.ecran" => {
                        etat.source = entrees.get("entree").copied();
                    }
                    _ => change = false,
                }
            }
            if change {
                etat.version += 1;
            }
            etat.signature = signature;
            etat.temps = temps;
            etat.duree = Some(debut.elapsed());
            self.etats.insert(id, etat);
            rapport.recalcules.push(id);
        }
        self.queue.submit(Some(encodeur.finish()));
        Ok(rapport)
    }

    fn assurer_texture(&mut self, etat: &mut EtatNoeud) {
        if etat.texture.is_none() {
            let t = self.prendre_texture();
            etat.vue = Some(t.create_view(&Default::default()));
            etat.texture = Some(t);
        }
    }

    fn dessiner(
        &mut self,
        etat: &mut EtatNoeud,
        encodeur: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        uni: Uniformes,
        a: &wgpu::TextureView,
        b: &wgpu::TextureView,
    ) {
        self.assurer_texture(etat);
        let device = &self.device;
        let tampon = etat.uniformes.get_or_insert_with(|| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("projekt.uniformes"),
                size: std::mem::size_of::<Uniformes>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        self.queue.write_buffer(tampon, 0, bytemuck::bytes_of(&uni));
        let liaison = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("projekt.liaison"),
            layout: &self.layout_liaison,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: tampon.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(a) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(b) },
            ],
        });
        passe(encodeur, etat.vue.as_ref().unwrap(), None, Some((pipeline, &liaison)));
    }

    /// Compile le code utilisateur ; l'erreur est un message lisible dont les lignes
    /// sont celles du code saisi (le préambule est placé après le code).
    fn compiler_shader(&self, code: &str) -> Result<wgpu::RenderPipeline, String> {
        let garde = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("projekt.shader_utilisateur"),
            source: wgpu::ShaderSource::Wgsl(shaders::source_shader(code).into()),
        });
        let pipeline =
            pipeline_plein_ecran(&self.device, &self.layout_pipeline, &module, "projekt.shader_utilisateur");
        match pollster::block_on(garde.pop()) {
            None => Ok(pipeline),
            Some(e) => Err(nettoyer_erreur(&e.to_string())),
        }
    }

    /// Lit la texture d'un nœud sur le CPU en RGBA8. Les valeurs linéaires `Rgba16Float`
    /// sont bornées à [0, 1] puis quantifiées sur 8 bits (sans conversion sRGB).
    pub fn read_rgba8(&self, node: NodeId) -> Result<image::RgbaImage, EngineError> {
        let texture = self.texture(node).ok_or(EngineError::PasDeTexture(node))?;
        let (l, h) = self.resolution;
        let octets_ligne = l * 8;
        let ligne_alignee = octets_ligne.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let tampon = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("projekt.lecture"),
            size: (ligne_alignee * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &tampon,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ligne_alignee),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        tampon.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| EngineError::Lecture(e.to_string()))?;
        rx.recv()
            .map_err(|e| EngineError::Lecture(e.to_string()))?
            .map_err(|e| EngineError::Lecture(e.to_string()))?;
        let donnees = tampon.slice(..).get_mapped_range().map_err(|e| EngineError::Lecture(e.to_string()))?;
        let mut img = image::RgbaImage::new(l, h);
        for y in 0..h {
            let ligne = &donnees[(y * ligne_alignee) as usize..][..octets_ligne as usize];
            for x in 0..l {
                let px = &ligne[(x * 8) as usize..][..8];
                let c = |i: usize| {
                    let f = f16_vers_f32(u16::from_le_bytes([px[i * 2], px[i * 2 + 1]]));
                    (f.clamp(0.0, 1.0) * 255.0).round() as u8
                };
                img.put_pixel(x, y, image::Rgba([c(0), c(1), c(2), c(3)]));
            }
        }
        drop(donnees);
        tampon.unmap();
        Ok(img)
    }
}

fn float(v: &ParamValue) -> f32 {
    match v {
        ParamValue::Float(f) => *f,
        ParamValue::Int(i) => *i as f32,
        _ => 0.0,
    }
}

fn entier(v: &ParamValue) -> i32 {
    match v {
        ParamValue::Int(i) => *i,
        ParamValue::Float(f) => *f as i32,
        _ => 0,
    }
}

/// Une passe plein écran : soit un effacement, soit un dessin avec pipeline et liaison.
fn passe(
    enc: &mut wgpu::CommandEncoder,
    cible: &wgpu::TextureView,
    effacer: Option<wgpu::Color>,
    dessin: Option<(&wgpu::RenderPipeline, &wgpu::BindGroup)>,
) {
    let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("projekt.passe"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: cible,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(effacer.unwrap_or(wgpu::Color::TRANSPARENT)),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    if let Some((pipeline, liaison)) = dessin {
        p.set_pipeline(pipeline);
        p.set_bind_group(0, liaison, &[]);
        p.draw(0..3, 0..1);
    }
}

fn pipeline_plein_ecran(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    nom: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(nom),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT_TEXTURE,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Retire les séquences d'échappement ANSI éventuelles du message d'erreur.
fn nettoyer_erreur(msg: &str) -> String {
    let mut s = String::new();
    let mut it = msg.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' && it.peek() == Some(&'[') {
            for d in it.by_ref() {
                if d.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            s.push(c);
        }
    }
    s.trim().to_string()
}

fn f16_vers_f32(bits: u16) -> f32 {
    let signe = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exposant = ((bits >> 10) & 0x1f) as i32;
    let mantisse = (bits & 0x3ff) as f32;
    match exposant {
        0 => signe * mantisse * 2f32.powi(-24),
        31 => {
            if mantisse == 0.0 {
                signe * f32::INFINITY
            } else {
                f32::NAN
            }
        }
        e => signe * (1.0 + mantisse / 1024.0) * 2f32.powi(e - 15),
    }
}
