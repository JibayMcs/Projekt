//! Rendu 3D : pipelines avec tampon de profondeur, tampons de sommets et d'instances,
//! topologies points, lignes et triangles, et une [`Camera`] perspective (matrices vue et
//! projection, orbite, champ de vision).
//!
//! Le shader WGSL définit `vs` et `fs` ; ses ressources sont dans le groupe 0 (voir
//! [`crate::liaisons`]), visibles des deux étages. Les sommets entrent par les
//! `@location(n)` des [`DispositionSommets`], numérotés dans l'ordre des attributs.

use crate::etat_gpu::FORMAT_PROFONDEUR;
use crate::liaisons::{Liaison, TypeLiaison, disposition, groupe};
use crate::plein_ecran::nettoyer_erreur;

/// Matrice 4x4 en colonnes (`m[colonne][ligne]`), comme `mat4x4<f32>` en WGSL : `bytemuck`
/// la copie telle quelle dans un tampon d'uniformes.
pub type Mat4 = [[f32; 4]; 4];

pub fn identite() -> Mat4 {
    [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]
}

/// Produit `a * b` (b appliquée en premier).
pub fn multiplier(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut r = [[0.0; 4]; 4];
    for (c, col) in r.iter_mut().enumerate() {
        for (l, v) in col.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[k][l] * b[c][k]).sum();
        }
    }
    r
}

fn soustraire(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn produit_vectoriel(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn produit_scalaire(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normaliser(v: [f32; 3]) -> [f32; 3] {
    let n = produit_scalaire(v, v).sqrt().max(1e-12);
    [v[0] / n, v[1] / n, v[2] / n]
}

/// Caméra perspective, repère main droite (Y vers le haut), profondeur clip de 0 à 1 comme wgpu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub position: [f32; 3],
    pub cible: [f32; 3],
    pub haut: [f32; 3],
    /// Champ de vision vertical, en degrés.
    pub champ_de_vision: f32,
    pub aspect: f32,
    pub proche: f32,
    pub loin: f32,
}

impl Camera {
    /// Caméra en orbite autour de `centre` : `azimut` (autour de Y) et `elevation` en
    /// degrés, `distance` au centre. Azimut 0, élévation 0 : sur l'axe +Z, regardant -Z.
    pub fn orbite(centre: [f32; 3], distance: f32, azimut: f32, elevation: f32, champ_de_vision: f32, aspect: f32) -> Self {
        let (az, el) = (azimut.to_radians(), elevation.clamp(-89.0, 89.0).to_radians());
        let position = [
            centre[0] + distance * el.cos() * az.sin(),
            centre[1] + distance * el.sin(),
            centre[2] + distance * el.cos() * az.cos(),
        ];
        Self { position, cible: centre, haut: [0.0, 1.0, 0.0], champ_de_vision, aspect, proche: 0.05, loin: 100.0 }
    }

    /// Matrice de vue (monde vers caméra).
    pub fn vue(&self) -> Mat4 {
        let f = normaliser(soustraire(self.cible, self.position));
        let s = normaliser(produit_vectoriel(f, self.haut));
        let u = produit_vectoriel(s, f);
        [
            [s[0], u[0], -f[0], 0.0],
            [s[1], u[1], -f[1], 0.0],
            [s[2], u[2], -f[2], 0.0],
            [-produit_scalaire(s, self.position), -produit_scalaire(u, self.position), produit_scalaire(f, self.position), 1.0],
        ]
    }

    /// Matrice de projection perspective (caméra vers clip, z de 0 à 1).
    pub fn projection(&self) -> Mat4 {
        let f = 1.0 / (self.champ_de_vision.to_radians() / 2.0).tan();
        let (n, l) = (self.proche, self.loin);
        [
            [f / self.aspect, 0.0, 0.0, 0.0],
            [0.0, f, 0.0, 0.0],
            [0.0, 0.0, l / (n - l), -1.0],
            [0.0, 0.0, n * l / (n - l), 0.0],
        ]
    }

    /// `projection * vue`, à passer au shader en uniforme.
    pub fn vue_projection(&self) -> Mat4 {
        multiplier(&self.projection(), &self.vue())
    }
}

/// Un tampon de sommets (ou d'instances) : son pas, sa taille de pas et ses attributs.
#[derive(Debug, Clone)]
pub struct DispositionSommets {
    /// `Vertex` (un pas par sommet) ou `Instance` (un pas par instance).
    pub pas: wgpu::VertexStepMode,
    pub stride: u64,
    /// `(format, décalage en octets)`, les `@location` se suivent d'un tampon au suivant.
    pub attributs: Vec<(wgpu::VertexFormat, u64)>,
}

/// Réglage d'un pipeline de rendu 3D.
#[derive(Debug, Clone)]
pub struct ConfigRendu3d {
    pub format: wgpu::TextureFormat,
    pub topologie: wgpu::PrimitiveTopology,
    /// Test et écriture de profondeur ([`FORMAT_PROFONDEUR`]) : la passe doit alors recevoir
    /// un tampon de profondeur.
    pub profondeur: bool,
    pub culling: Option<wgpu::Face>,
    pub dispositions: Vec<DispositionSommets>,
    pub liaisons: Vec<TypeLiaison>,
    /// Mélange additif (couleur et alpha ajoutés à la cible) au lieu de l'écrasement.
    pub additif: bool,
    /// Nombre d'échantillons de la cible (1 ou 4) : le pipeline doit correspondre à la passe.
    pub echantillons: u32,
    /// Écriture dans le tampon de profondeur (faux pour un arrière-plan).
    pub ecriture_profondeur: bool,
    /// Comparaison de profondeur (`Less` par défaut ; `Always` désactive l'occlusion).
    pub comparaison: wgpu::CompareFunction,
    /// Deuxième cible couleur de même format (location 1), par exemple l'émission du halo.
    pub deuxieme_cible: bool,
}

impl ConfigRendu3d {
    /// Triangles, profondeur active, sans culling ni liaison.
    pub fn new(format: wgpu::TextureFormat) -> Self {
        Self {
            format,
            topologie: wgpu::PrimitiveTopology::TriangleList,
            profondeur: true,
            culling: None,
            dispositions: Vec::new(),
            liaisons: Vec::new(),
            additif: false,
            echantillons: 1,
            ecriture_profondeur: true,
            comparaison: wgpu::CompareFunction::Less,
            deuxieme_cible: false,
        }
    }
}

/// Pipeline de rendu 3D.
pub struct PipelineRendu3d {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    types: Vec<TypeLiaison>,
    profondeur: bool,
}

/// Où dessiner : couleur et, si le pipeline a la profondeur, tampon de profondeur.
pub struct Cible3d<'a> {
    pub couleur: &'a wgpu::TextureView,
    pub profondeur: Option<&'a wgpu::TextureView>,
    /// Couleur d'effacement (RGBA linéaire) ; la profondeur est effacée à 1.
    pub fond: [f32; 4],
}

/// Ce qui est dessiné.
pub struct Dessin<'a> {
    /// Tampons de sommets, dans l'ordre des [`ConfigRendu3d::dispositions`].
    pub sommets: &'a [&'a wgpu::Buffer],
    /// Tampon d'indices u32 et leur nombre ; sinon on dessine `nb_sommets` sommets.
    pub indices: Option<(&'a wgpu::Buffer, u32)>,
    pub nb_sommets: u32,
    pub nb_instances: u32,
}

impl PipelineRendu3d {
    /// Compile `source` (points d'entrée `vs` et `fs`). L'erreur est un message lisible.
    pub fn compiler(device: &wgpu::Device, nom: &str, source: &str, config: &ConfigRendu3d) -> Result<Self, String> {
        let garde = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let layout = disposition(device, nom, &config.liaisons, wgpu::ShaderStages::VERTEX_FRAGMENT);
        let layout_pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(nom),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(nom),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let mut emplacement = 0;
        let attributs: Vec<Vec<wgpu::VertexAttribute>> = config
            .dispositions
            .iter()
            .map(|d| {
                d.attributs
                    .iter()
                    .map(|&(format, offset)| {
                        emplacement += 1;
                        wgpu::VertexAttribute { format, offset, shader_location: emplacement - 1 }
                    })
                    .collect()
            })
            .collect();
        let tampons: Vec<Option<wgpu::VertexBufferLayout>> = config
            .dispositions
            .iter()
            .zip(&attributs)
            .map(|(d, a)| Some(wgpu::VertexBufferLayout { array_stride: d.stride, step_mode: d.pas, attributes: a }))
            .collect();
        let cible = Some(wgpu::ColorTargetState {
            format: config.format,
            blend: config.additif.then(|| {
                let ajout = wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                };
                wgpu::BlendState { color: ajout, alpha: ajout }
            }),
            write_mask: wgpu::ColorWrites::ALL,
        });
        let cibles: Vec<Option<wgpu::ColorTargetState>> =
            if config.deuxieme_cible { vec![cible.clone(), cible] } else { vec![cible] };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(nom),
            layout: Some(&layout_pipeline),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &tampons,
            },
            primitive: wgpu::PrimitiveState { topology: config.topologie, cull_mode: config.culling, ..Default::default() },
            depth_stencil: config.profondeur.then(|| wgpu::DepthStencilState {
                format: FORMAT_PROFONDEUR,
                depth_write_enabled: Some(config.ecriture_profondeur),
                depth_compare: Some(config.comparaison),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: config.echantillons, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &cibles,
            }),
            multiview_mask: None,
            cache: None,
        });
        match pollster::block_on(garde.pop()) {
            None => Ok(Self { pipeline, layout, types: config.liaisons.clone(), profondeur: config.profondeur }),
            Some(e) => Err(nettoyer_erreur(&e.to_string())),
        }
    }

    /// Encode une passe qui efface la cible puis dessine.
    pub fn dessiner(
        &self,
        device: &wgpu::Device,
        encodeur: &mut wgpu::CommandEncoder,
        cible: &Cible3d<'_>,
        liaisons: &[Liaison<'_>],
        dessin: &Dessin<'_>,
    ) {
        let liaison = groupe(device, &self.layout, &self.types, liaisons);
        let [r, g, b, a] = cible.fond.map(f64::from);
        let profondeur = self.profondeur.then(|| wgpu::RenderPassDepthStencilAttachment {
            view: cible.profondeur.expect("ce pipeline a besoin d'un tampon de profondeur"),
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
            stencil_ops: None,
        });
        let mut passe = encodeur.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("projekt.passe_3d"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: cible.couleur,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: profondeur,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        passe.set_pipeline(&self.pipeline);
        passe.set_bind_group(0, &liaison, &[]);
        for (i, t) in dessin.sommets.iter().enumerate() {
            passe.set_vertex_buffer(i as u32, t.slice(..));
        }
        let instances = 0..dessin.nb_instances.max(1);
        match dessin.indices {
            Some((tampon, n)) => {
                passe.set_index_buffer(tampon.slice(..), wgpu::IndexFormat::Uint32);
                passe.draw_indexed(0..n, 0, instances);
            }
            None => passe.draw(0..dessin.nb_sommets, instances),
        }
    }
}

/// Passe de rendu 3D qui accueille plusieurs dessins (une scène : fond, puis un dessin par
/// objet), avec multi-échantillonnage et une deuxième cible optionnelle.
pub struct PasseScene<'a> {
    /// Cible couleur ; multi-échantillonnée si `resolution` est donnée.
    pub couleur: &'a wgpu::TextureView,
    /// Texture à un échantillon où la cible multi-échantillonnée est résolue.
    pub resolution: Option<&'a wgpu::TextureView>,
    /// Deuxième cible (location 1) et sa résolution éventuelle.
    pub deuxieme: Option<(&'a wgpu::TextureView, Option<&'a wgpu::TextureView>)>,
    pub profondeur: &'a wgpu::TextureView,
    /// Couleur d'effacement de la première cible ; la deuxième est effacée à transparent.
    pub fond: [f32; 4],
}

impl<'a> PasseScene<'a> {
    /// Ouvre la passe : effacement des cibles et de la profondeur (à 1).
    pub fn ouvrir<'e>(&self, encodeur: &'e mut wgpu::CommandEncoder) -> wgpu::RenderPass<'e> {
        let [r, g, b, a] = self.fond.map(f64::from);
        let ops = |c: wgpu::Color, resolu: bool| wgpu::Operations {
            load: wgpu::LoadOp::Clear(c),
            // Une cible multi-échantillonnée résolue n'a pas besoin d'être conservée.
            store: if resolu { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
        };
        let mut cibles = vec![Some(wgpu::RenderPassColorAttachment {
            view: self.couleur,
            depth_slice: None,
            resolve_target: self.resolution,
            ops: ops(wgpu::Color { r, g, b, a }, self.resolution.is_some()),
        })];
        if let Some((vue, resolution)) = self.deuxieme {
            cibles.push(Some(wgpu::RenderPassColorAttachment {
                view: vue,
                depth_slice: None,
                resolve_target: resolution,
                ops: ops(wgpu::Color::TRANSPARENT, resolution.is_some()),
            }));
        }
        encodeur.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("projekt.passe_scene"),
            color_attachments: &cibles,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: self.profondeur,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }
}

impl PipelineRendu3d {
    /// Dessine dans une passe déjà ouverte (voir [`PasseScene::ouvrir`]).
    pub fn dessiner_dans(&self, device: &wgpu::Device, passe: &mut wgpu::RenderPass<'_>, liaisons: &[Liaison<'_>], dessin: &Dessin<'_>) {
        let liaison = groupe(device, &self.layout, &self.types, liaisons);
        passe.set_pipeline(&self.pipeline);
        passe.set_bind_group(0, &liaison, &[]);
        for (i, t) in dessin.sommets.iter().enumerate() {
            passe.set_vertex_buffer(i as u32, t.slice(..));
        }
        let instances = 0..dessin.nb_instances.max(1);
        match dessin.indices {
            Some((tampon, n)) => {
                passe.set_index_buffer(tampon.slice(..), wgpu::IndexFormat::Uint32);
                passe.draw_indexed(0..n, 0, instances);
            }
            None => passe.draw(0..dessin.nb_sommets, instances),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::etat_gpu::TamponProfondeur;
    use crate::tests::moteur;
    use wgpu::util::DeviceExt;

    const SHADER: &str = r#"
struct Uniformes { vp: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: Uniformes;
struct Sortie { @builtin(position) pos: vec4<f32>, @location(0) couleur: vec3<f32> };
@vertex
fn vs(@location(0) p: vec3<f32>, @location(1) decalage: vec4<f32>, @location(2) couleur: vec4<f32>) -> Sortie {
    var o: Sortie;
    o.pos = u.vp * vec4<f32>(p + decalage.xyz, 1.0);
    o.couleur = couleur.rgb;
    return o;
}
@fragment
fn fs(in: Sortie) -> @location(0) vec4<f32> { return vec4<f32>(in.couleur, 1.0); }
"#;

    #[test]
    fn la_camera_projette_le_centre_au_milieu_de_l_ecran() {
        let c = Camera::orbite([0.0; 3], 3.0, 0.0, 0.0, 60.0, 1.0);
        let m = c.vue_projection();
        let (x, y, z, w) = (m[3][0], m[3][1], m[3][2], m[3][3]); // image de l'origine
        assert!(x.abs() < 1e-5 && y.abs() < 1e-5);
        assert!((0.0..1.0).contains(&(z / w)), "profondeur ndc {}", z / w);
        // Un point plus proche de la caméra (z = +1) a une profondeur plus petite.
        let p = |z: f32| (m[0][2] * 0.0 + m[1][2] * 0.0 + m[2][2] * z + m[3][2]) / (m[2][3] * z + m[3][3]);
        assert!(p(1.0) < p(0.0));
    }

    /// Deux instances du même triangle : la proche (rouge) est dessinée AVANT la lointaine
    /// (verte). Sans test de profondeur, le vert recouvrirait le rouge au centre.
    #[test]
    fn un_triangle_est_rendu_avec_profondeur_et_camera_perspective() {
        let Some(e) = moteur() else { return };
        let (device, queue) = (e.device(), e.queue());
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let (l, h) = (32u32, 32u32);
        let couleur = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test.couleur"),
            size: wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let vue = couleur.create_view(&Default::default());
        let prof = TamponProfondeur::new(device, l, h);

        let mut config = ConfigRendu3d::new(format);
        config.liaisons = vec![TypeLiaison::Uniforme];
        config.dispositions = vec![
            DispositionSommets { pas: wgpu::VertexStepMode::Vertex, stride: 12, attributs: vec![(wgpu::VertexFormat::Float32x3, 0)] },
            DispositionSommets {
                pas: wgpu::VertexStepMode::Instance,
                stride: 32,
                attributs: vec![(wgpu::VertexFormat::Float32x4, 0), (wgpu::VertexFormat::Float32x4, 16)],
            },
        ];
        let pipeline = PipelineRendu3d::compiler(device, "test.3d", SHADER, &config).expect("compilation");

        let sommets: [f32; 9] = [-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 0.0, 1.0, 0.0];
        let instances: [f32; 16] = [
            0.0, 0.0, 1.0, 0.0, /**/ 1.0, 0.0, 0.0, 1.0, // proche, rouge
            0.0, 0.0, -1.0, 0.0, /**/ 0.0, 1.0, 0.0, 1.0, // loin, vert
        ];
        let tampon = |octets: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: octets,
                usage: wgpu::BufferUsages::VERTEX,
            })
        };
        let tv = tampon(bytemuck::cast_slice(&sommets));
        let ti = tampon(bytemuck::cast_slice(&instances));
        let camera = Camera::orbite([0.0; 3], 4.0, 0.0, 0.0, 60.0, l as f32 / h as f32);
        let vp = camera.vue_projection();

        let mut enc = device.create_command_encoder(&Default::default());
        pipeline.dessiner(
            device,
            &mut enc,
            &Cible3d { couleur: &vue, profondeur: Some(&prof.vue), fond: [0.0, 0.0, 1.0, 1.0] },
            &[Liaison::Uniforme(bytemuck::bytes_of(&vp))],
            &Dessin { sommets: &[&tv, &ti], indices: None, nb_sommets: 3, nb_instances: 2 },
        );
        let ligne_alignee = (l * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let lecture = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (ligne_alignee * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            couleur.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &lecture,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ligne_alignee), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
        );
        queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        lecture.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        let d = lecture.slice(..).get_mapped_range().unwrap();
        let px = |x: u32, y: u32| -> [u8; 4] { d[(y * ligne_alignee + x * 4) as usize..][..4].try_into().unwrap() };
        assert_eq!(px(16, 18), [255, 0, 0, 255], "le triangle proche doit masquer le lointain");
        assert_eq!(px(1, 1), [0, 0, 255, 255], "le fond reste bleu hors du triangle");
    }
}
