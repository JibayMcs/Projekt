//! GPU resource bindings shared by compute passes ([`crate::compute`]) and 3D renders
//! ([`crate::render3d`]): the shader declares its resources in group 0, at the binding
//! equal to the position of the binding in the list (0, 1, 2...).

use wgpu::util::DeviceExt;

/// Type of a binding (the layout of group 0, fixed when the pipeline is created).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BindingKind {
    /// `var<uniform> x: T;`: bytes copied into a fresh buffer on every pass.
    Uniform,
    /// `var t: texture_2d<f32>;` read by `textureLoad` (not filterable).
    Texture,
    /// `var t: texture_2d<f32>;` also read by `textureSample*` with a [`BindingKind::Sampler`].
    FilterableTexture,
    /// `var t: texture_depth_2d;` read by `textureLoad` (a depth buffer).
    Depth,
    /// `var t: texture_depth_multisampled_2d;` read by `textureLoad` with a sample index.
    DepthMultisampled,
    /// `var s: sampler;` linear (see `Context::sampler`).
    Sampler,
    /// `var<storage, read> x: array<T>;` (or `read_write` if `read_only` is false).
    Storage { read_only: bool },
    /// `var t: texture_storage_2d<FORMAT, write>;`: texture written by the compute pass.
    StorageTexture(wgpu::TextureFormat),
}

/// Bound resource, in the same order as the pipeline's [`BindingKind`]s.
pub enum Binding<'a> {
    Uniform(&'a [u8]),
    /// A uniform buffer the caller owns and writes itself, to share it between passes.
    UniformBuffer(&'a wgpu::Buffer),
    Texture(&'a wgpu::TextureView),
    Sampler(&'a wgpu::Sampler),
    Storage(&'a wgpu::Buffer),
    StorageTexture(&'a wgpu::TextureView),
}

pub(crate) fn bind_group_layout(
    device: &wgpu::Device,
    name: &str,
    types: &[BindingKind],
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayout {
    let inputs: Vec<wgpu::BindGroupLayoutEntry> = types
        .iter()
        .enumerate()
        .map(|(i, t)| wgpu::BindGroupLayoutEntry {
            binding: i as u32,
            visibility: visibility,
            ty: match *t {
                BindingKind::Uniform => wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                BindingKind::Texture | BindingKind::FilterableTexture => wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: *t == BindingKind::FilterableTexture },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                BindingKind::Depth | BindingKind::DepthMultisampled => wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: *t == BindingKind::DepthMultisampled,
                },
                BindingKind::Sampler => wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                BindingKind::Storage { read_only } => wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: read_only },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                BindingKind::StorageTexture(format) => wgpu::BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format,
                    view_dimension: wgpu::TextureViewDimension::D2,
                },
            },
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(name), entries: &inputs })
}

pub(crate) fn bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    types: &[BindingKind],
    bindings: &[Binding<'_>],
) -> wgpu::BindGroup {
    assert_eq!(types.len(), bindings.len(), "number of bindings differs from the pipeline's");
    // Uniform buffers are created first: the entries borrow them afterwards.
    let uniforms: Vec<Option<wgpu::Buffer>> = bindings
        .iter()
        .map(|l| match l {
            Binding::Uniform(bytes) => Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("projekt.gpu_uniforms"),
                contents: bytes,
                usage: wgpu::BufferUsages::UNIFORM,
            })),
            _ => None,
        })
        .collect();
    let inputs: Vec<wgpu::BindGroupEntry> = bindings
        .iter()
        .zip(&uniforms)
        .enumerate()
        .map(|(i, (l, u))| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: match l {
                Binding::Uniform(_) => u.as_ref().expect("uniform buffer").as_entire_binding(),
                Binding::Texture(v) | Binding::StorageTexture(v) => wgpu::BindingResource::TextureView(v),
                Binding::Sampler(s) => wgpu::BindingResource::Sampler(s),
                Binding::UniformBuffer(b) | Binding::Storage(b) => b.as_entire_binding(),
            },
        })
        .collect();
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("projekt.gpu_binding"), layout, entries: &inputs })
}
