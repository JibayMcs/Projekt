//! Opérateurs « passe plein écran » : un fragment WGSL, des uniformes calculés depuis les
//! paramètres, des entrées Texture. La plupart des nœuds Texture s'écrivent ainsi en
//! quelques dizaines de lignes (voir `src/operateurs/texture_mix.rs`).
//!
//! Le module WGSL d'un opérateur est `entete(entrees) + fragment`. L'en-tête déclare :
//! - `u` : les uniformes ([`Uniformes`] : `u.p`, `u.q`, `u.r`, `u.s`, `u.t` libres, `u.globales` rempli
//!   par le moteur avec (temps, largeur, hauteur, 0)) ;
//! - `smp` : un sampler linéaire ;
//! - une `texture_2d<f32>` par entrée, nommée comme l'entrée (`a`, `b`, `entree`...) ;
//! - `SortieSommet` (`pos`, `uv`, origine de `uv` en haut à gauche) et le sommet `vs`.
//!
//! Le fragment définit `@fragment fn fs(in: SortieSommet) -> @location(0) vec4<f32>`.
//!
//! Pour plusieurs passes (flou, rétroaction), un opérateur écrit à la main garde ses
//! textures de travail ([`Contexte::creer_texture`]) et appelle [`Contexte::dessiner`]
//! plusieurs fois avec des pipelines obtenus par [`Contexte::pipeline`].

use std::marker::PhantomData;

use crate::operateur::{Contexte, Operateur, Params, Resultat};

/// Uniformes d'un opérateur plein écran (`u` en WGSL), 6 x vec4<f32>.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Uniformes {
    pub p: [f32; 4],
    pub q: [f32; 4],
    pub r: [f32; 4],
    /// (temps, largeur, hauteur, 0) : rempli par [`OperateurPleinEcran`] ; libre à qui
    /// appelle [`Contexte::dessiner`] directement.
    pub globales: [f32; 4],
    /// Quatrième vec4 libre (`u.s` en WGSL), zéro par défaut : utile quand il faut plus de
    /// 12 valeurs (par exemple deux couleurs et des réglages).
    pub s: [f32; 4],
    /// Cinquième vec4 libre (`u.t` en WGSL), zéro par défaut.
    pub t: [f32; 4],
}

impl Uniformes {
    /// Uniformes avec `p` donné, le reste à zéro.
    pub fn p(p: [f32; 4]) -> Self {
        Self { p, ..Default::default() }
    }
}

/// En-tête WGSL commun, avec une texture par nom d'entrée (bindings 2, 3...).
pub fn entete(entrees: &[&str]) -> String {
    let mut s = String::from(
        r#"
struct Uniformes { p: vec4<f32>, q: vec4<f32>, r: vec4<f32>, globales: vec4<f32>, s: vec4<f32>, t: vec4<f32> };
@group(0) @binding(0) var<uniform> u: Uniformes;
@group(0) @binding(1) var smp: sampler;
"#,
    );
    for (i, nom) in entrees.iter().enumerate() {
        s.push_str(&format!("@group(0) @binding({}) var {nom}: texture_2d<f32>;\n", i + 2));
    }
    s.push_str(
        r#"
struct SortieSommet { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs(@builtin(vertex_index) i: u32) -> SortieSommet {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: SortieSommet;
    o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x, 1.0 - xy.y);
    return o;
}
"#,
    );
    s
}

/// Pipeline de rendu plein écran (un triangle) et sa disposition de liaison.
pub struct PipelinePleinEcran {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    nb_textures: usize,
}

impl PipelinePleinEcran {
    /// Compile un module WGSL complet (en-tête compris, voir [`entete`]) avec `nb_textures`
    /// textures liées, pour une cible de format `format`. L'erreur est un message lisible.
    pub fn compiler(
        device: &wgpu::Device,
        nom: &str,
        source: &str,
        nb_textures: usize,
        format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        Self::compiler_avec(device, nom, source, source, "fs", nb_textures, format)
    }

    /// Comme [`compiler`](Self::compiler), avec deux sources : `source_sommets` fournit `vs`
    /// (en général [`entete`] seul), `source_fragment` le point d'entrée `entree_fragment`.
    /// Sert quand le fragment vient d'un autre langage traduit en WGSL (voir `texture.glsl`).
    /// Les deux sources doivent déclarer les mêmes liaisons pour le fragment.
    pub fn compiler_avec(
        device: &wgpu::Device,
        nom: &str,
        source_sommets: &str,
        source_fragment: &str,
        entree_fragment: &str,
        nb_textures: usize,
        format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        let garde = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let entree = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let mut entrees = vec![
            entree(
                0,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            entree(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
        ];
        for i in 0..nb_textures {
            entrees.push(entree(
                2 + i as u32,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ));
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(nom), entries: &entrees });
        let layout_pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(nom),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module_sommets = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(nom),
            source: wgpu::ShaderSource::Wgsl(source_sommets.into()),
        });
        let module_fragment = (source_fragment != source_sommets).then(|| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(nom),
                source: wgpu::ShaderSource::Wgsl(source_fragment.into()),
            })
        });
        let module_fragment = module_fragment.as_ref().unwrap_or(&module_sommets);
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(nom),
            layout: Some(&layout_pipeline),
            vertex: wgpu::VertexState {
                module: &module_sommets,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: module_fragment,
                entry_point: Some(entree_fragment),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        match pollster::block_on(garde.pop()) {
            None => Ok(Self { pipeline, layout, nb_textures }),
            Some(e) => Err(nettoyer_erreur(&e.to_string())),
        }
    }

    /// Encode une passe qui dessine le triangle plein écran dans `cible`.
    pub(crate) fn dessiner(
        &self,
        device: &wgpu::Device,
        encodeur: &mut wgpu::CommandEncoder,
        sampler: &wgpu::Sampler,
        cible: &wgpu::TextureView,
        uniformes: &Uniformes,
        textures: &[&wgpu::TextureView],
    ) {
        use wgpu::util::DeviceExt;
        assert_eq!(textures.len(), self.nb_textures, "nombre de textures différent de celui du pipeline");
        // Un tampon par passe : plusieurs passes d'une même image gardent chacune leurs valeurs.
        let tampon = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("projekt.uniformes"),
            contents: bytemuck::bytes_of(uniformes),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let mut entrees = vec![
            wgpu::BindGroupEntry { binding: 0, resource: tampon.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
        ];
        for (i, t) in textures.iter().enumerate() {
            entrees.push(wgpu::BindGroupEntry { binding: 2 + i as u32, resource: wgpu::BindingResource::TextureView(t) });
        }
        let liaison = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("projekt.liaison"),
            layout: &self.layout,
            entries: &entrees,
        });
        passe(encodeur, cible, wgpu::Color::TRANSPARENT, Some((&self.pipeline, &liaison)));
    }
}

/// Une passe plein écran : effacement, puis dessin éventuel.
pub(crate) fn passe(
    enc: &mut wgpu::CommandEncoder,
    cible: &wgpu::TextureView,
    effacer: wgpu::Color,
    dessin: Option<(&wgpu::RenderPipeline, &wgpu::BindGroup)>,
) {
    let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("projekt.passe"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: cible,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(effacer), store: wgpu::StoreOp::Store },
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

/// Retire les séquences d'échappement ANSI éventuelles d'un message d'erreur.
pub(crate) fn nettoyer_erreur(msg: &str) -> String {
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

/// Un opérateur à une seule passe plein écran, décrit par des constantes et une fonction.
/// L'enregistrer avec [`plein_ecran!`](crate::plein_ecran).
pub trait PleinEcran: 'static {
    /// Fragment WGSL (après l'en-tête [`entete`]) : définit `fn fs`.
    const FRAGMENT: &'static str;
    /// Entrées Texture liées au shader, dans l'ordre ; chacune est une variable WGSL du
    /// même nom. Une entrée non reliée est une texture vide (1x1 transparente).
    const ENTREES: &'static [&'static str] = &[];
    /// Uniformes `u.p`, `u.q`, `u.r` (et `u.globales`, réécrit ensuite par le moteur).
    fn uniformes(ctx: &Contexte<'_>) -> Uniformes;
    /// Le résultat dépend-il du temps ?
    fn temporel(_params: &Params<'_>) -> bool {
        false
    }
}

/// Adaptateur [`PleinEcran`] vers [`Operateur`].
pub struct OperateurPleinEcran<T: PleinEcran>(PhantomData<T>);

impl<T: PleinEcran> Default for OperateurPleinEcran<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<T: PleinEcran> Operateur for OperateurPleinEcran<T> {
    fn temporel(&self, params: &Params<'_>) -> bool {
        T::temporel(params)
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let pipeline = ctx.pipeline(std::any::type_name::<T>(), T::ENTREES, || format!("{}{}", entete(T::ENTREES), T::FRAGMENT))?;
        let mut u = T::uniformes(ctx);
        u.globales = [ctx.temps, sortie.largeur as f32, sortie.hauteur as f32, ctx.dt];
        let vues: Vec<wgpu::TextureView> = T::ENTREES.iter().map(|e| ctx.vue_ou_vide(e)).collect();
        let refs: Vec<&wgpu::TextureView> = vues.iter().collect();
        ctx.dessiner(&pipeline, &sortie.vue, &u, &refs);
        Ok(Resultat::Image)
    }
}

/// Déclare un opérateur plein écran pour un type de nœud :
/// `plein_ecran!("texture.mix", Mix);` où `Mix: PleinEcran`.
#[macro_export]
macro_rules! plein_ecran {
    ($kind:literal, $type:ty) => {
        $crate::operateur!($kind, $crate::OperateurPleinEcran<$type>);
    };
}
