//! Liaisons de ressources GPU communes aux passes compute ([`crate::compute`]) et aux rendus
//! 3D ([`crate::rendu3d`]) : le shader déclare ses ressources dans le groupe 0, au binding
//! égal à la position de la liaison dans la liste (0, 1, 2...).

use wgpu::util::DeviceExt;

/// Type d'une liaison (la disposition du groupe 0, fixée à la création du pipeline).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeLiaison {
    /// `var<uniform> x: T;` : octets copiés dans un tampon neuf à chaque passe.
    Uniforme,
    /// `var t: texture_2d<f32>;` lue par `textureLoad` (non filtrable).
    Texture,
    /// `var t: texture_2d<f32>;` lue aussi par `textureSample*` avec un [`TypeLiaison::Echantillonneur`].
    TextureFiltrable,
    /// `var s: sampler;` linéaire (voir `Contexte::sampler`).
    Echantillonneur,
    /// `var<storage, read> x: array<T>;` (ou `read_write` si `lecture_seule` est faux).
    Stockage { lecture_seule: bool },
    /// `var t: texture_storage_2d<FORMAT, write>;` : texture écrite par la passe compute.
    TextureStockage(wgpu::TextureFormat),
}

/// Ressource liée, dans le même ordre que les [`TypeLiaison`] du pipeline.
pub enum Liaison<'a> {
    Uniforme(&'a [u8]),
    Texture(&'a wgpu::TextureView),
    Echantillonneur(&'a wgpu::Sampler),
    Stockage(&'a wgpu::Buffer),
    TextureStockage(&'a wgpu::TextureView),
}

pub(crate) fn disposition(
    device: &wgpu::Device,
    nom: &str,
    types: &[TypeLiaison],
    visibilite: wgpu::ShaderStages,
) -> wgpu::BindGroupLayout {
    let entrees: Vec<wgpu::BindGroupLayoutEntry> = types
        .iter()
        .enumerate()
        .map(|(i, t)| wgpu::BindGroupLayoutEntry {
            binding: i as u32,
            visibility: visibilite,
            ty: match *t {
                TypeLiaison::Uniforme => wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                TypeLiaison::Texture | TypeLiaison::TextureFiltrable => wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: *t == TypeLiaison::TextureFiltrable },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                TypeLiaison::Echantillonneur => wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                TypeLiaison::Stockage { lecture_seule } => wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: lecture_seule },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                TypeLiaison::TextureStockage(format) => wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format,
                    view_dimension: wgpu::TextureViewDimension::D2,
                },
            },
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(nom), entries: &entrees })
}

pub(crate) fn groupe(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    types: &[TypeLiaison],
    liaisons: &[Liaison<'_>],
) -> wgpu::BindGroup {
    assert_eq!(types.len(), liaisons.len(), "nombre de liaisons différent de celui du pipeline");
    // Les tampons d'uniformes sont créés d'abord : les entrées les empruntent ensuite.
    let uniformes: Vec<Option<wgpu::Buffer>> = liaisons
        .iter()
        .map(|l| match l {
            Liaison::Uniforme(octets) => Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("projekt.uniformes_gpu"),
                contents: octets,
                usage: wgpu::BufferUsages::UNIFORM,
            })),
            _ => None,
        })
        .collect();
    let entrees: Vec<wgpu::BindGroupEntry> = liaisons
        .iter()
        .zip(&uniformes)
        .enumerate()
        .map(|(i, (l, u))| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: match l {
                Liaison::Uniforme(_) => u.as_ref().expect("tampon d'uniformes").as_entire_binding(),
                Liaison::Texture(v) | Liaison::TextureStockage(v) => wgpu::BindingResource::TextureView(v),
                Liaison::Echantillonneur(s) => wgpu::BindingResource::Sampler(s),
                Liaison::Stockage(b) => b.as_entire_binding(),
            },
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("projekt.liaison_gpu"), layout, entries: &entrees })
}
