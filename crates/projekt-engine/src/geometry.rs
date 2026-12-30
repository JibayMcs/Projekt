//! 3D geometry: the shared representation of nodes of the `Geometry` port type.
//!
//! A [`Geometry`] is a [`Mesh`] (position / normal / uv vertices and indices, shared by `Rc`:
//! a Transform or Instances never copy the vertices) and a list of [`Instance`] (4x4 matrix
//! and color). A simple mesh has a single white identity instance. The GPU buffers (vertices,
//! indices, edges, instances, texture) are created on demand, once, then reused by every node
//! that draws the geometry.
//!
//! The material is apart from the points: a geometry that only differs by its material (see
//! [`Geometry::same_points`]) shares the vertices, the instances, their GPU buffers and the
//! computed bake, and the Geometry nodes downstream do not compute their points again.
//!
//! Coordinate system: right-handed, Y up. Triangles are front-facing counter-clockwise when
//! seen from outside, and normals point out of the surface. The `uv` origin is at the top left
//! of the image (like the engine textures and glTF); closed meshes repeat their vertices on the
//! seam so that the `uv` have no jump.
//!
//! Point clouds: a mesh with vertices but no triangle index is a point cloud; `texture.render3d`
//! draws it as points. Its vertices may carry a color ([`Mesh::colors`]) and a zero normal (an
//! unlit point, see `texture.render3d`). A geometry may also carry Gaussian splats
//! ([`Geometry::splats`], see [`crate::splats`]), in the same local space as the mesh.
//!
//! Particles: a geometry may carry particles simulated on the GPU ([`Geometry::particles`], see
//! [`crate::particles3d`]), placed by its instances. The CPU never sees their points: the nodes
//! that read or move points refuse them with an error (see `Producer::PARTICLE_INPUTS` in
//! `operators/geometry_common.rs`).
//!
//! Deformers: a geometry may carry a stack of point edits not applied yet
//! ([`Geometry::deformers`], see [`crate::deform`]); [`Geometry::baked`] applies them.

use std::cell::OnceCell;
use std::collections::HashSet;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

use wgpu::util::DeviceExt;

use crate::deform::Deformer;
use crate::material::{Light, Material};
use crate::particles3d::ParticleCloud;
use crate::particles3d::forces::ParticleForces;
use crate::splats::{MAX_SPLATS, SplatCloud};
use crate::render3d::{Mat4, identity, multiply};

/// Maximum number of instances of a geometry and of vertices of a baked mesh (safety limit).
pub const MAX_INSTANCES: usize = 1_000_000;
pub const MAX_VERTICES: usize = 8_000_000;

/// A vertex: position, normal (unit length) and texture coordinate. 32 bytes.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// An instance of a mesh: model matrix (columns), linear RGBA color, time offset and free
/// value. 88 bytes, read as is by the vertex shaders.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Instance {
    pub matrix: Mat4,
    pub color: [f32; 4],
    /// Offset of the instant of this copy, in seconds (0: the project time).
    pub time: f32,
    /// Free per-copy parameter, for the material shaders (`s.instance_value`).
    pub value: f32,
}

impl Instance {
    pub fn identity() -> Self {
        Self { matrix: identity(), color: [1.0; 4], time: 0.0, value: 0.0 }
    }
}

/// 8-bit RGBA image carried by a mesh (base texture of a glTF).
pub type Rgba8Image = image::RgbaImage;

/// Light emitted by a mesh itself (emissive factor and texture of a glTF material). The 3D
/// render uses it when the geometry has no material; a material replaces the factor with its own
/// emission, which this texture modulates unless the material brings an emission texture.
pub struct MeshEmission {
    /// Linear RGB factor, already multiplied by the emissive strength.
    pub color: [f32; 3],
    pub texture: Option<Rc<Rgba8Image>>,
}

/// Vertices, indices and optional texture: the shared part of a geometry.
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    /// Triangles: three indices per face. Empty with vertices: a point cloud.
    pub indices: Vec<u32>,
    pub texture: Option<Rc<Rgba8Image>>,
    /// Optional per-vertex LINEAR RGBA colors, one per vertex (same length as `vertices`;
    /// a mismatched length is ignored). `None` means white. The renderer multiplies them with
    /// the material and instance colors. On the GPU they are a separate vertex stream of
    /// `Unorm16x4` (8 bytes per vertex, clamped to `[0, 1]`). Alpha: see `texture.render3d`
    /// (points fade by dithering, surfaces stay opaque).
    pub colors: Option<Vec<[f32; 4]>>,
    gpu: OnceCell<MeshBuffers>,
    gpu_texture: OnceCell<(wgpu::Texture, wgpu::TextureView)>,
    /// Optional emission of the mesh (see [`MeshEmission`]).
    pub emission: Option<Rc<MeshEmission>>,
    gpu_emission: OnceCell<(wgpu::Texture, wgpu::TextureView)>,
}

/// GPU buffers of a mesh.
pub struct MeshBuffers {
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub index_count: u32,
    /// Unique edges (two indices per edge), for the wireframe.
    pub edges: wgpu::Buffer,
    pub edge_count: u32,
    /// Per-vertex colors as `Unorm16x4` (white when the mesh has none).
    pub colors: wgpu::Buffer,
}

/// Linear RGBA color to the `Unorm16x4` vertex format of [`MeshBuffers::colors`].
pub fn color_to_unorm16(c: [f32; 4]) -> [u16; 4] {
    c.map(|v| (v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16)
}

impl Mesh {
    pub fn new(vertices: Vec<Vertex>, indices: Vec<u32>) -> Self {
        Self { vertices, indices, texture: None, colors: None, gpu: OnceCell::new(), gpu_texture: OnceCell::new(), emission: None, gpu_emission: OnceCell::new() }
    }

    /// Point cloud: vertices without triangles.
    pub fn points(vertices: Vec<Vertex>, colors: Option<Vec<[f32; 4]>>) -> Self {
        Self::new(vertices, Vec::new()).with_colors(colors)
    }

    /// Same mesh with per-vertex linear RGBA colors (see [`Mesh::colors`]).
    pub fn with_colors(mut self, colors: Option<Vec<[f32; 4]>>) -> Self {
        self.colors = colors;
        self
    }

    /// True if the mesh has vertices but no triangle: it is drawn as points.
    pub fn is_point_cloud(&self) -> bool {
        !self.vertices.is_empty() && self.indices.is_empty()
    }

    /// Per-vertex colors if they match the vertices.
    pub fn vertex_colors(&self) -> Option<&[[f32; 4]]> {
        self.colors.as_deref().filter(|c| c.len() == self.vertices.len())
    }

    /// Color of vertex `i` (white without colors).
    pub fn color(&self, i: usize) -> [f32; 4] {
        self.vertex_colors().map_or([1.0; 4], |c| c[i])
    }

    /// GPU bytes of the color stream for the vertices `order` (indices into the vertices).
    pub fn color_stream(&self, order: impl Iterator<Item = usize>) -> Vec<[u16; 4]> {
        match self.vertex_colors() {
            Some(c) => order.map(|i| color_to_unorm16(c[i])).collect(),
            None => order.map(|_| [u16::MAX; 4]).collect(),
        }
    }

    pub fn with_texture(mut self, texture: Option<Rc<Rgba8Image>>) -> Self {
        self.texture = texture;
        self
    }

    /// Same mesh with its own emission (see [`Mesh::emission`]).
    pub fn with_emission(mut self, emission: Option<Rc<MeshEmission>>) -> Self {
        self.emission = emission;
        self
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Bounding box (min, max), `None` if the mesh is empty.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let mut it = self.vertices.iter().map(|s| s.position);
        let first = it.next()?;
        Some(it.fold((first, first), |(mut mn, mut mx), p| {
            for k in 0..3 {
                mn[k] = mn[k].min(p[k]);
                mx[k] = mx[k].max(p[k]);
            }
            (mn, mx)
        }))
    }

    /// Unique edges of the mesh (index pairs, the smaller first).
    pub fn edges(&self) -> Vec<u32> {
        let mut views = HashSet::new();
        let mut edges = Vec::new();
        for t in self.indices.as_chunks::<3>().0 {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                // Duplicated vertices on a seam share the same position: they are merged.
                let key = (a.min(b), a.max(b));
                if a != b && views.insert(key) {
                    edges.extend([key.0, key.1]);
                }
            }
        }
        edges
    }

    /// GPU buffers, created on first request.
    pub fn buffers(&self, device: &wgpu::Device) -> &MeshBuffers {
        self.gpu.get_or_init(|| {
            let create = |bytes: &[u8], usage: wgpu::BufferUsages| {
                // An empty buffer is invalid: a padding word, never drawn (zero count).
                let empty = [0u8; 16];
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("projekt.geometry"),
                    contents: if bytes.is_empty() { &empty } else { bytes },
                    usage,
                })
            };
            let edges = self.edges();
            let colors = self.color_stream(0..self.vertices.len());
            MeshBuffers {
                vertices: create(bytemuck::cast_slice(&self.vertices), wgpu::BufferUsages::VERTEX),
                indices: create(bytemuck::cast_slice(&self.indices), wgpu::BufferUsages::INDEX),
                index_count: self.indices.len() as u32,
                edges: create(bytemuck::cast_slice(&edges), wgpu::BufferUsages::INDEX),
                edge_count: edges.len() as u32,
                colors: create(bytemuck::cast_slice(&colors), wgpu::BufferUsages::VERTEX),
            }
        })
    }

    /// GPU view of the mesh texture, if it has one.
    pub fn texture_view(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<&wgpu::TextureView> {
        let image = self.texture.as_ref()?;
        Some(&self.gpu_texture.get_or_init(|| upload_image(device, queue, image)).1)
    }

    /// GPU view of the emissive texture, if the mesh has one.
    pub fn emission_view(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<&wgpu::TextureView> {
        let image = self.emission.as_ref()?.texture.as_ref()?;
        Some(&self.gpu_emission.get_or_init(|| upload_image(device, queue, image)).1)
    }
}

fn upload_image(device: &wgpu::Device, queue: &wgpu::Queue, image: &Rgba8Image) -> (wgpu::Texture, wgpu::TextureView) {
    let (l, h) = image.dimensions();
    let texture = device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some("projekt.geometry.texture"),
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
    let view = texture.create_view(&Default::default());
    (texture, view)
}

impl std::fmt::Debug for Mesh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Mesh({} vertices, {} triangles{})", self.vertices.len(), self.triangle_count(), if self.vertex_colors().is_some() { ", colors" } else { "" })
    }
}

/// One polyline of a [`Shape`]. Points are in the local space of the node that produced them
/// (a 2D shape lies in the XY plane).
#[derive(Debug, Clone, PartialEq)]
pub struct Contour {
    pub points: Vec<[f32; 3]>,
    pub closed: bool,
}

/// Vector outline carried next to the mesh by `geometry.line`, `geometry.circle` and
/// `geometry.text`: the path read by `geometry.sweep` and the shape read by `geometry.extrude`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shape {
    pub contours: Vec<Contour>,
}

/// Value of a `Geometry` port: a shared mesh and its instances.
pub struct Geometry {
    pub mesh: Rc<Mesh>,
    /// Shared, like the mesh: a change of material copies nothing.
    pub instances: Rc<[Instance]>,
    /// Material set by the `geometry.material` node (3D rendering has a default one).
    pub material: Option<Rc<Material>>,
    /// Light carried by a `geometry.light` node (empty mesh, no instance).
    pub light: Option<Light>,
    /// Outline of a path or of a 2D shape, if the producer has one (see [`Shape`]).
    pub shape: Option<Rc<Shape>>,
    /// Gaussian splats, in the local space of the mesh (the instances place them too). Not
    /// drawn by `texture.render3d` yet.
    pub splats: Option<Rc<SplatCloud>>,
    /// Particles simulated on the GPU, in the local space of the mesh (the instances place them
    /// too). The value changes with each state of the simulation.
    pub particles: Option<Rc<ParticleCloud>>,
    /// Forces and colliders for the `forces` input of `geometry.particles` (empty mesh, no
    /// instance). Only the nodes that build such a list hand it over.
    pub forces: Option<Rc<ParticleForces>>,
    /// Point edits recorded but not applied to `mesh` and `splats` (empty for most geometries),
    /// applied in order by [`Geometry::baked`]. They work in the local space of the mesh and
    /// index the points like [`crate::points`]: nodes that only change the instances, the
    /// material or the light carry them along.
    pub deformers: Rc<[Deformer]>,
    /// A geometry whose stack is a prefix of `deformers` and whose points, once baked, are
    /// those of this one before the remaining deformers: its bake is reused (see
    /// [`Geometry::baking_from`]).
    bake_source: Option<Rc<Geometry>>,
    baked: OnceCell<Rc<Geometry>>,
    /// Shared by the geometries that have the same `instances`.
    gpu_instances: Rc<OnceCell<wgpu::Buffer>>,
}

impl Geometry {
    /// One mesh, one white identity instance.
    pub fn from_mesh(mesh: Mesh) -> Self {
        Self::with_instances(Rc::new(mesh), vec![Instance::identity()])
    }

    pub fn with_instances(mesh: Rc<Mesh>, instances: impl Into<Rc<[Instance]>>) -> Self {
        Self {
            mesh,
            instances: instances.into(),
            material: None,
            light: None,
            shape: None,
            splats: None,
            particles: None,
            forces: None,
            deformers: Rc::new([]),
            bake_source: None,
            baked: OnceCell::new(),
            gpu_instances: Rc::default(),
        }
    }

    /// A splat cloud alone: empty mesh, one white identity instance.
    pub fn from_splats(splats: SplatCloud) -> Self {
        Self::from_mesh(Mesh::new(Vec::new(), Vec::new())).with_splats(Some(Rc::new(splats)))
    }

    /// Particles alone: empty mesh, one white identity instance.
    pub fn from_particles(particles: Rc<ParticleCloud>) -> Self {
        let mut g = Self::from_mesh(Mesh::new(Vec::new(), Vec::new()));
        g.particles = Some(particles);
        g
    }

    /// Forces and colliders alone: no vertex, no instance.
    pub fn from_forces(forces: Rc<ParticleForces>) -> Self {
        let mut g = Self::with_instances(Rc::new(Mesh::new(Vec::new(), Vec::new())), Vec::new());
        g.forces = Some(forces);
        g
    }

    /// Same geometry with other splats.
    pub fn with_splats(mut self, splats: Option<Rc<SplatCloud>>) -> Self {
        self.splats = splats;
        self
    }

    /// Takes the material, the light, the splats, the particles and the deformers from `other` (for
    /// nodes that rebuild the instances or the mesh: the splats and particles follow, untouched). A node that rebuilds
    /// the points reads a baked geometry, whose stack is empty.
    pub fn inheriting_from(mut self, other: &Geometry) -> Self {
        self.material = other.material.clone();
        self.light = other.light;
        self.splats = other.splats.clone();
        self.particles = other.particles.clone();
        self.deformers = other.deformers.clone();
        self
    }

    /// Declares that the points of this geometry are those of `source` followed by the
    /// deformers of this one beyond the stack of `source` (same vertices and splats, or a point
    /// cloud of the same vertices): its bake then starts from the bake of `source` instead of
    /// starting over. For nodes that only change the instances, the material or the stack.
    pub fn baking_from(mut self, source: &Rc<Geometry>) -> Self {
        if !source.deformers.is_empty() {
            self.bake_source = Some(source.clone());
        }
        self
    }

    pub(crate) fn bake_source(&self) -> Option<&Rc<Geometry>> {
        self.bake_source.as_ref()
    }

    /// Same instances, material, light, splats, outline and deformers, sharing everything.
    pub fn passed_through(self: &Rc<Self>) -> Self {
        let mut out = Self::with_instances(self.mesh.clone(), self.instances.clone()).inheriting_from(self);
        out.shape = self.shape.clone();
        out.baking_from(self)
    }

    /// Same geometry with `mesh` (the same vertices, possibly as a point cloud) and one more
    /// deformer: O(1) in the number of points. The outline is dropped.
    pub fn with_deformer(self: &Rc<Self>, mesh: Rc<Mesh>, deformer: Deformer) -> Self {
        debug_assert_eq!(mesh.vertices.len(), self.mesh.vertices.len());
        let mut out = Self::with_instances(mesh, self.instances.clone()).inheriting_from(self);
        out.deformers = self.deformers.iter().cloned().chain(std::iter::once(deformer)).collect();
        out.bake_source = Some(self.clone());
        out
    }

    /// The geometry with its deformers applied on the CPU (see [`crate::deform::bake`]),
    /// computed once per geometry. A geometry without deformers is its own bake.
    pub fn baked(self: &Rc<Self>) -> Rc<Geometry> {
        self.baked_ref().clone()
    }

    /// [`Geometry::baked`], borrowed.
    pub fn baked_ref(self: &Rc<Self>) -> &Rc<Geometry> {
        if self.deformers.is_empty() {
            return self;
        }
        self.baked.get_or_init(|| Rc::new(crate::deform::bake(self)))
    }

    /// True once the deformed points have been computed (see [`Geometry::baked`]).
    #[cfg(test)]
    pub(crate) fn is_baked(&self) -> bool {
        self.baked.get().is_some()
    }

    pub fn splat_count(&self) -> usize {
        self.splats.as_ref().map_or(0, |s| s.len())
    }

    /// Same geometry with an outline attached.
    pub fn with_shape(mut self, shape: Shape) -> Self {
        self.shape = Some(Rc::new(shape));
        self
    }

    /// A light: no vertex, no instance.
    pub fn from_light(light: Light) -> Self {
        let mut g = Self::with_instances(Rc::new(Mesh::new(Vec::new(), Vec::new())), Vec::new());
        g.light = Some(light);
        g
    }

    /// Same geometry, other material (the outline is dropped).
    pub fn with_material(&self, material: Material) -> Self {
        let mut g = Self::with_instances(self.mesh.clone(), self.instances.clone());
        g.share_instance_buffer(self);
        g.material = Some(Rc::new(material));
        g.light = self.light;
        g.splats = self.splats.clone();
        g.particles = self.particles.clone();
        g.deformers = self.deformers.clone();
        g
    }

    /// Reuses the GPU instance buffer of `other`, which has the same instances.
    pub(crate) fn share_instance_buffer(&mut self, other: &Geometry) {
        debug_assert!(Rc::ptr_eq(&self.instances, &other.instances));
        self.gpu_instances = other.gpu_instances.clone();
    }

    /// This geometry with `material` in place of its own, sharing all the rest, the computed
    /// bake included: nothing is copied, computed or uploaded again.
    pub(crate) fn restyled_material(&self, material: Option<Rc<Material>>) -> Self {
        let mut g = Self::with_instances(self.mesh.clone(), self.instances.clone());
        g.share_instance_buffer(self);
        g.material = material.clone();
        g.light = self.light;
        g.shape = self.shape.clone();
        g.splats = self.splats.clone();
        g.particles = self.particles.clone();
        g.deformers = self.deformers.clone();
        g.bake_source = self.bake_source.clone();
        if let Some(baked) = self.baked.get() {
            // A bake has no deformer: this does not recurse further.
            let _ = g.baked.set(Rc::new(baked.restyled_material(material)));
        }
        g
    }

    /// True if only the materials of the two geometries may differ: same mesh, instances,
    /// splats, particles, deformers, light and outline.
    pub(crate) fn same_points(&self, other: &Geometry) -> bool {
        let same_shape = match (&self.shape, &other.shape) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        self == other && self.light == other.light && same_shape
    }

    /// Same mesh (shared vertices and buffers), other instances.
    pub fn with_other_instances(&self, instances: impl Into<Rc<[Instance]>>) -> Self {
        Self::with_instances(self.mesh.clone(), instances).inheriting_from(self)
    }

    pub fn vertex_count(&self) -> usize {
        self.mesh.vertices.len()
    }

    pub fn instance_count(&self) -> usize {
        self.instances.len()
    }

    /// GPU buffer of the instances, created on first request.
    pub fn instance_buffer(&self, device: &wgpu::Device) -> &wgpu::Buffer {
        self.gpu_instances.get_or_init(|| {
            let empty = [Instance::identity()];
            let bytes: &[Instance] = if self.instances.is_empty() { &empty } else { &self.instances };
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("projekt.instances"),
                contents: bytemuck::cast_slice(bytes),
                usage: wgpu::BufferUsages::VERTEX,
            })
        })
    }

    /// Bounding box (min, max) in local space of the mesh vertices, of the splat centers and of
    /// the particles (estimated, see [`ParticleCloud::bounds`]); `None` if all are empty.
    pub fn local_bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let splats = self.splats.as_ref().and_then(|s| s.bounds());
        let particles = self.particles.as_ref().map(|p| p.bounds);
        let boxes = [self.mesh.bounds(), splats, particles].into_iter().flatten();
        boxes.reduce(|a, b| (std::array::from_fn(|k| a.0[k].min(b.0[k])), std::array::from_fn(|k| a.1[k].max(b.1[k]))))
    }

    /// Bounding sphere (center, radius) of all the instances (mesh and splats); `None` if empty.
    pub fn bounding_sphere(&self) -> Option<([f32; 3], f32)> {
        let (mn, mx) = self.local_bounds()?;
        let corners: Vec<[f32; 3]> = (0..8)
            .map(|k| [if k & 1 == 0 { mn[0] } else { mx[0] }, if k & 2 == 0 { mn[1] } else { mx[1] }, if k & 4 == 0 { mn[2] } else { mx[2] }])
            .collect();
        let (mut bmin, mut bmax) = ([f32::MAX; 3], [f32::MIN; 3]);
        // At most a few thousand sampled instances: enough to frame the preview.
        let step = (self.instances.len() / 4096).max(1);
        for i in self.instances.iter().step_by(step) {
            for c in &corners {
                let p = transform_point(&i.matrix, *c);
                for k in 0..3 {
                    bmin[k] = bmin[k].min(p[k]);
                    bmax[k] = bmax[k].max(p[k]);
                }
            }
        }
        if bmin[0] > bmax[0] {
            return None;
        }
        let center = [(bmin[0] + bmax[0]) / 2.0, (bmin[1] + bmax[1]) / 2.0, (bmin[2] + bmax[2]) / 2.0];
        let radius = ((bmax[0] - bmin[0]).powi(2) + (bmax[1] - bmin[1]).powi(2) + (bmax[2] - bmin[2]).powi(2)).sqrt() / 2.0;
        Some((center, radius))
    }

    /// Bakes the instances into the vertices: a single mesh where each instance is copied with
    /// its matrix applied (instance colors are not kept).
    pub fn bake(&self) -> Result<Mesh, String> {
        let m = &*self.mesh;
        if m.vertices.len().saturating_mul(self.instances.len()) > MAX_VERTICES {
            return Err(projekt_i18n::t!("engine.geometry.too_many_vertices", max = MAX_VERTICES));
        }
        let mut vertices = Vec::with_capacity(m.vertices.len() * self.instances.len());
        let mut indices = Vec::with_capacity(m.indices.len() * self.instances.len());
        for i in self.instances.iter() {
            let base = vertices.len() as u32;
            let cof = cofactors(&i.matrix);
            vertices.extend(m.vertices.iter().map(|s| Vertex {
                position: transform_point(&i.matrix, s.position),
                normal: normalize(apply3(&cof, s.normal)),
                uv: s.uv,
            }));
            let flipped = determinant3(&i.matrix) < 0.0;
            for t in m.indices.as_chunks::<3>().0 {
                // A mirror (negative determinant) reverses the face orientation.
                let (a, b, c) = (base + t[0], base + t[1], base + t[2]);
                indices.extend(if flipped { [a, c, b] } else { [a, b, c] });
            }
        }
        let colors = m.vertex_colors().map(|c| {
            let mut all = Vec::with_capacity(c.len() * self.instances.len());
            for _ in self.instances.iter() {
                all.extend_from_slice(c);
            }
            all
        });
        Ok(Mesh::new(vertices, indices).with_texture(m.texture.clone()).with_emission(m.emission.clone()).with_colors(colors))
    }

    /// Bakes the instances into the splats: one copy of the cloud per instance, transformed by
    /// its matrix (see [`SplatCloud::transformed`]; instance colors are not kept). `None`
    /// without splats.
    pub fn bake_splats(&self) -> Result<Option<SplatCloud>, String> {
        let Some(s) = self.splats.as_deref() else { return Ok(None) };
        let count = s.len().saturating_mul(self.instances.len());
        if count > MAX_SPLATS {
            return Err(projekt_i18n::t!("engine.splats.too_many", count = count, max = MAX_SPLATS));
        }
        let mut out = SplatCloud::with_capacity(count, s.sh_degree);
        for i in self.instances.iter() {
            if i.matrix == identity() {
                out.append(s);
            } else {
                out.append(&s.transformed(&i.matrix));
            }
        }
        Ok(Some(out))
    }
}

impl PartialEq for Geometry {
    fn eq(&self, other: &Self) -> bool {
        let same_splats = match (&self.splats, &other.splats) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        let same_particles = match (&self.particles, &other.particles) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        let same_forces = match (&self.forces, &other.forces) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        let same_deformers = Rc::ptr_eq(&self.deformers, &other.deformers) || self.deformers == other.deformers;
        Rc::ptr_eq(&self.mesh, &other.mesh)
            && (Rc::ptr_eq(&self.instances, &other.instances) || self.instances == other.instances)
            && same_splats && same_particles && same_forces && same_deformers
    }
}

impl std::fmt::Debug for Geometry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Geometry({:?}, {} instances, {} splats, {} deformers", self.mesh, self.instances.len(), self.splat_count(), self.deformers.len())?;
        if let Some(p) = &self.particles {
            write!(f, ", {p:?}")?;
        }
        f.write_str(")")
    }
}

// ---------------------------------------------------------------------------------------------
// Matrices (columns: m[column][row], like `mat4x4<f32>`)

/// Model matrix: scale, then rotation (X, then Y, then Z; degrees), then translation.
#[allow(clippy::needless_range_loop)]
pub fn trs_matrix(position: [f32; 3], rotation_deg: [f32; 3], scale: [f32; 3]) -> Mat4 {
    let rotation = multiply(&rotation_z(rotation_deg[2]), &multiply(&rotation_y(rotation_deg[1]), &rotation_x(rotation_deg[0])));
    let mut m = rotation;
    for (c, e) in scale.iter().enumerate() {
        for l in 0..3 {
            m[c][l] *= e;
        }
    }
    m[3] = [position[0], position[1], position[2], 1.0];
    m
}

pub fn translation(p: [f32; 3]) -> Mat4 {
    let mut m = identity();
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

pub fn scale(e: [f32; 3]) -> Mat4 {
    [[e[0], 0.0, 0.0, 0.0], [0.0, e[1], 0.0, 0.0], [0.0, 0.0, e[2], 0.0], [0.0, 0.0, 0.0, 1.0]]
}

/// Image of a point under the matrix.
pub fn transform_point(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
    let mut r = [0.0; 3];
    for (l, v) in r.iter_mut().enumerate() {
        *v = m[0][l] * p[0] + m[1][l] * p[1] + m[2][l] * p[2] + m[3][l];
    }
    r
}

type Mat3 = [[f32; 3]; 3];

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn column3(m: &Mat4, c: usize) -> [f32; 3] {
    [m[c][0], m[c][1], m[c][2]]
}

pub(crate) fn determinant3(m: &Mat4) -> f32 {
    let (a, b, c) = (column3(m, 0), column3(m, 1), column3(m, 2));
    let x = cross(b, c);
    a[0] * x[0] + a[1] * x[1] + a[2] * x[2]
}

/// Cofactor matrix of the 3x3 part (columns `b x c`, `c x a`, `a x b`): it transforms normals
/// correctly, even with a non-uniform scale.
pub(crate) fn cofactors(m: &Mat4) -> Mat3 {
    let (a, b, c) = (column3(m, 0), column3(m, 1), column3(m, 2));
    [cross(b, c), cross(c, a), cross(a, b)]
}

pub(crate) fn apply3(m: &Mat3, v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2],
        m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2],
        m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2],
    ]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if n > 1e-12 { [v[0] / n, v[1] / n, v[2] / n] } else { [0.0, 1.0, 0.0] }
}

/// Recomputes smoothed normals (sum of the face normals weighted by area).
pub fn compute_normals(vertices: &mut [Vertex], indices: &[u32]) {
    let mut sum = vec![[0.0f32; 3]; vertices.len()];
    for t in indices.as_chunks::<3>().0 {
        let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
        let (pa, pb, pc) = (vertices[a].position, vertices[b].position, vertices[c].position);
        let n = cross([pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]], [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]]);
        for i in [a, b, c] {
            for k in 0..3 {
                sum[i][k] += n[k];
            }
        }
    }
    for (s, n) in vertices.iter_mut().zip(sum) {
        s.normal = normalize(n);
    }
}

/// Merges geometries into a single baked mesh (instances applied). The texture (and the mesh
/// emission) is only kept if all the parts share the same one. Vertex colors are kept if any part
/// has some (white for the others). The splat clouds are baked the same way (each part's instances
/// applied) and concatenated.
pub fn merge(parts: &[&Geometry]) -> Result<Geometry, String> {
    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut textures: Vec<Option<Rc<Rgba8Image>>> = Vec::new();
    let mut emissions: Vec<Option<Rc<MeshEmission>>> = Vec::new();
    let mut colors: Option<Vec<[f32; 4]>> = None;
    let mut splats: Option<SplatCloud> = None;
    for g in parts {
        let baked = g.bake()?;
        if vertices.len() + baked.vertices.len() > MAX_VERTICES {
            return Err(projekt_i18n::t!("engine.geometry.too_many_vertices", max = MAX_VERTICES));
        }
        let base = vertices.len() as u32;
        match (&mut colors, baked.vertex_colors()) {
            (Some(all), c) => all.extend(c.map_or_else(|| vec![[1.0; 4]; baked.vertices.len()], <[_]>::to_vec)),
            (None, Some(c)) => {
                let mut all = vec![[1.0; 4]; vertices.len()];
                all.extend_from_slice(c);
                colors = Some(all);
            }
            (None, None) => {}
        }
        vertices.extend_from_slice(&baked.vertices);
        indices.extend(baked.indices.iter().map(|i| i + base));
        textures.push(baked.texture.clone());
        emissions.push(baked.emission.clone());
        if let Some(s) = g.bake_splats()? {
            let total = splats.as_ref().map_or(0, |a| a.len()) + s.len();
            if total > MAX_SPLATS {
                return Err(projekt_i18n::t!("engine.splats.too_many", count = total, max = MAX_SPLATS));
            }
            match &mut splats {
                Some(all) => all.append(&s),
                None => splats = Some(s),
            }
        }
    }
    let texture = match textures.first() {
        Some(Some(t)) if textures.iter().all(|x| x.as_ref().is_some_and(|x| Rc::ptr_eq(x, t))) => Some(t.clone()),
        _ => None,
    };
    let emission = match emissions.first() {
        Some(Some(e)) if emissions.iter().all(|x| x.as_ref().is_some_and(|x| Rc::ptr_eq(x, e))) => Some(e.clone()),
        _ => None,
    };
    let mesh = Mesh::new(vertices, indices).with_texture(texture).with_emission(emission).with_colors(colors);
    Ok(Geometry::from_mesh(mesh).with_splats(splats.map(Rc::new)))
}

// ---------------------------------------------------------------------------------------------
// Primitives

fn grid_indices(columns: u32, rows: u32, base: u32, reversed: bool) -> Vec<u32> {
    let mut indices = Vec::with_capacity((columns * rows * 6) as usize);
    for j in 0..rows {
        for i in 0..columns {
            let a = base + j * (columns + 1) + i;
            let (b, c) = (a + 1, a + columns + 1);
            let d = c + 1;
            if reversed {
                indices.extend([a, b, c, b, d, c]);
            } else {
                indices.extend([a, c, b, b, c, d]);
            }
        }
    }
    indices
}

/// Sphere of the given radius: `segments` meridians (at least 3), `rings` parallels (at least
/// 2). `(segments + 1) * (rings + 1)` vertices: the seam column is duplicated (u = 0 and
/// u = 1) and each pole carries one vertex per meridian, which avoids any `uv` jump.
pub fn sphere(radius: f32, segments: u32, rings: u32) -> Mesh {
    let (s, r) = (segments.max(3), rings.max(2));
    let mut vertices = Vec::with_capacity(((s + 1) * (r + 1)) as usize);
    for j in 0..=r {
        let phi = PI * j as f32 / r as f32;
        for i in 0..=s {
            let theta = TAU * i as f32 / s as f32;
            let n = [phi.sin() * theta.sin(), phi.cos(), phi.sin() * theta.cos()];
            vertices.push(Vertex { position: n.map(|v| v * radius), normal: n, uv: [i as f32 / s as f32, j as f32 / r as f32] });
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
    Mesh::new(vertices, indices)
}

/// XZ plane (normal +Y), centered, subdivided into `columns` x `rows` cells.
pub fn plane(width: f32, depth: f32, columns: u32, rows: u32) -> Mesh {
    let (c, l) = (columns.max(1), rows.max(1));
    let mut vertices = Vec::with_capacity(((c + 1) * (l + 1)) as usize);
    for j in 0..=l {
        for i in 0..=c {
            let (u, v) = (i as f32 / c as f32, j as f32 / l as f32);
            vertices.push(Vertex { position: [(u - 0.5) * width, 0.0, (v - 0.5) * depth], normal: [0.0, 1.0, 0.0], uv: [u, v] });
        }
    }
    Mesh::new(vertices, grid_indices(c, l, 0, false))
}

/// Centered cube with sides `size` (x, y, z), each face subdivided `subdivisions` times per
/// side: `6 * (subdivisions + 1)^2` vertices (edges have sharp normals).
pub fn cube(size: [f32; 3], subdivisions: u32) -> Mesh {
    let n = subdivisions.max(1);
    // (normal, u axis, v axis) with v x u = normal; u to the right, v toward the bottom of the image.
    let faces: [([f32; 3], [f32; 3], [f32; 3]); 6] = [
        ([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        ([0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
        ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
        ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, -1.0, 0.0]),
        ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]),
    ];
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for (normal, u, v) in faces {
        let base = vertices.len() as u32;
        for j in 0..=n {
            for i in 0..=n {
                let (fu, fv) = (i as f32 / n as f32, j as f32 / n as f32);
                let p: [f32; 3] = std::array::from_fn(|k| (normal[k] * 0.5 + (fu - 0.5) * u[k] + (fv - 0.5) * v[k]) * size[k]);
                vertices.push(Vertex { position: p, normal, uv: [fu, fv] });
            }
        }
        indices.extend(grid_indices(n, n, base, false));
    }
    Mesh::new(vertices, indices)
}

/// Torus around the Y axis: `radius` of the central circle, `tube_radius` of the section.
/// `segments` around the axis, `sections` around the tube; `(segments + 1) * (sections + 1)`
/// vertices, seam duplicated in both directions.
pub fn torus(radius: f32, tube_radius: f32, segments: u32, sections: u32) -> Mesh {
    let (m, s) = (segments.max(3), sections.max(3));
    let mut vertices = Vec::with_capacity(((m + 1) * (s + 1)) as usize);
    for j in 0..=s {
        let phi = TAU * j as f32 / s as f32;
        for i in 0..=m {
            let theta = TAU * i as f32 / m as f32;
            let e = [theta.sin(), 0.0, theta.cos()];
            let n = [phi.cos() * e[0], phi.sin(), phi.cos() * e[2]];
            let position = [e[0] * radius + n[0] * tube_radius, n[1] * tube_radius, e[2] * radius + n[2] * tube_radius];
            vertices.push(Vertex { position, normal: n, uv: [i as f32 / m as f32, j as f32 / s as f32] });
        }
    }
    Mesh::new(vertices, grid_indices(m, s, 0, true))
}

/// Centered cylinder around the Y axis: `segments` around, `height_segments` subdivisions along
/// the height, optional caps (discs with their own normal and a circular `uv`).
pub fn cylinder(radius: f32, height: f32, segments: u32, height_segments: u32, caps: bool) -> Mesh {
    let (s, h) = (segments.max(3), height_segments.max(1));
    let mut vertices = Vec::new();
    for j in 0..=h {
        let y = height * (0.5 - j as f32 / h as f32);
        for i in 0..=s {
            let theta = TAU * i as f32 / s as f32;
            let n = [theta.sin(), 0.0, theta.cos()];
            vertices.push(Vertex { position: [n[0] * radius, y, n[2] * radius], normal: n, uv: [i as f32 / s as f32, j as f32 / h as f32] });
        }
    }
    let mut indices = grid_indices(s, h, 0, false);
    if caps {
        for up in [true, false] {
            let (y, ny) = if up { (height / 2.0, 1.0) } else { (-height / 2.0, -1.0) };
            let center = vertices.len() as u32;
            vertices.push(Vertex { position: [0.0, y, 0.0], normal: [0.0, ny, 0.0], uv: [0.5, 0.5] });
            for i in 0..=s {
                let theta = TAU * i as f32 / s as f32;
                let (sn, cs) = (theta.sin(), theta.cos());
                vertices.push(Vertex { position: [sn * radius, y, cs * radius], normal: [0.0, ny, 0.0], uv: [0.5 + 0.5 * sn, 0.5 + 0.5 * cs * -ny] });
            }
            for i in 0..s {
                let (a, b) = (center + 1 + i, center + 2 + i);
                indices.extend(if up { [center, a, b] } else { [center, b, a] });
            }
        }
    }
    Mesh::new(vertices, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn well_oriented(m: &Mesh) {
        let mut checked = 0;
        for t in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.vertices[i as usize]);
            let n = cross(
                [b.position[0] - a.position[0], b.position[1] - a.position[1], b.position[2] - a.position[2]],
                [c.position[0] - a.position[0], c.position[1] - a.position[1], c.position[2] - a.position[2]],
            );
            let area = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if area < 1e-9 {
                continue;
            }
            let average: [f32; 3] = std::array::from_fn(|k| a.normal[k] + b.normal[k] + c.normal[k]);
            let d = n[0] * average[0] + n[1] * average[1] + n[2] * average[2];
            assert!(d > 0.0, "triangle {t:?} faces inward");
            checked += 1;
        }
        assert!(checked > 0);
    }

    fn unit_normals(m: &Mesh) {
        for s in &m.vertices {
            let n = s.normal;
            assert!(((n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() - 1.0).abs() < 1e-4, "{n:?}");
        }
    }

    fn valid_indices(m: &Mesh) {
        assert_eq!(m.indices.len() % 3, 0);
        assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
    }

    #[test]
    #[allow(clippy::needless_range_loop)]
    fn sphere_has_right_vertex_count_and_outward_normals() {
        let m = sphere(2.0, 16, 8);
        assert_eq!(m.vertices.len(), 17 * 9);
        valid_indices(&m);
        unit_normals(&m);
        well_oriented(&m);
        for s in &m.vertices {
            let p = s.position;
            assert!(((p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt() - 2.0).abs() < 1e-4);
            // The normal is the radial direction.
            for k in 0..3 {
                assert!((p[k] / 2.0 - s.normal[k]).abs() < 1e-4);
            }
        }
            // Triangles: 2 per cell, minus one per cell at the poles.
        assert_eq!(m.triangle_count(), 16 * 8 * 2 - 2 * 16);
    }

    #[test]
    fn sphere_has_no_uv_seam_jump() {
        let m = sphere(1.0, 12, 6);
        // Each row goes from u = 0 to u = 1 in regular steps: no jump inside a triangle.
        for row in 0..=6usize {
            let r = &m.vertices[row * 13..(row + 1) * 13];
            assert_eq!(r[0].uv[0], 0.0);
            assert_eq!(r[12].uv[0], 1.0);
            // Both edges of the seam are at the same place.
            for k in 0..3 {
                assert!((r[0].position[k] - r[12].position[k]).abs() < 1e-5);
            }
        }
        for t in m.indices.as_chunks::<3>().0 {
            let us: Vec<f32> = t.iter().map(|&i| m.vertices[i as usize].uv[0]).collect();
            let gap = us.iter().cloned().fold(f32::MIN, f32::max) - us.iter().cloned().fold(f32::MAX, f32::min);
            assert!(gap < 0.5, "uv jump in {t:?}: {us:?}");
        }
    }

    #[test]
    fn subdivided_plane_has_its_vertices_and_normal() {
        let m = plane(4.0, 2.0, 8, 4);
        assert_eq!(m.vertices.len(), 9 * 5);
        assert_eq!(m.triangle_count(), 8 * 4 * 2);
        valid_indices(&m);
        unit_normals(&m);
        well_oriented(&m);
        assert!(m.vertices.iter().all(|s| s.normal == [0.0, 1.0, 0.0] && s.position[1] == 0.0));
        let (mn, mx) = m.bounds().unwrap();
        assert_eq!((mn, mx), ([-2.0, 0.0, -1.0], [2.0, 0.0, 1.0]));
    }

    #[test]
    fn cube_has_twenty_four_vertices_and_sharp_normals() {
        let m = cube([2.0, 2.0, 2.0], 1);
        assert_eq!(m.vertices.len(), 24);
        assert_eq!(m.triangle_count(), 12);
        valid_indices(&m);
        unit_normals(&m);
        well_oriented(&m);
        let (mn, mx) = m.bounds().unwrap();
        assert_eq!((mn, mx), ([-1.0; 3], [1.0; 3]));
        assert_eq!(cube([1.0; 3], 3).vertices.len(), 6 * 16);
    }

    #[test]
    fn torus_has_its_vertices_and_radius() {
        let m = torus(1.0, 0.25, 24, 12);
        assert_eq!(m.vertices.len(), 25 * 13);
        valid_indices(&m);
        unit_normals(&m);
        well_oriented(&m);
        let (mn, mx) = m.bounds().unwrap();
        assert!((mx[0] - 1.25).abs() < 1e-4 && (mn[1] + 0.25).abs() < 1e-4 && (mx[1] - 0.25).abs() < 1e-4);
    }

    #[test]
    fn cylinder_has_optional_caps() {
        let without = cylinder(1.0, 2.0, 16, 2, false);
        assert_eq!(without.vertices.len(), 17 * 3);
        assert_eq!(without.triangle_count(), 16 * 2 * 2);
        let with = cylinder(1.0, 2.0, 16, 2, true);
        assert_eq!(with.vertices.len(), 17 * 3 + 2 * 18);
        assert_eq!(with.triangle_count(), 16 * 2 * 2 + 2 * 16);
        for m in [&without, &with] {
            valid_indices(m);
            unit_normals(m);
            well_oriented(m);
        }
        let (mn, mx) = with.bounds().unwrap();
        assert!((mx[1] - 1.0).abs() < 1e-5 && (mn[1] + 1.0).abs() < 1e-5);
    }

    #[test]
    fn trs_matrix_applies_scale_rotation_then_position() {
        // Scale 2 on X, 90 degree rotation around Z, translation (1, 0, 0).
        let m = trs_matrix([1.0, 0.0, 0.0], [0.0, 0.0, 90.0], [2.0, 1.0, 1.0]);
        let p = transform_point(&m, [1.0, 0.0, 0.0]);
        assert!((p[0] - 1.0).abs() < 1e-5 && (p[1] - 2.0).abs() < 1e-5 && p[2].abs() < 1e-5, "{p:?}");
    }

    #[test]
    #[allow(clippy::needless_range_loop)]
    fn bake_applies_instances_and_normals() {
        let g = Geometry::from_mesh(sphere(1.0, 8, 4));
        let two = g.with_other_instances(vec![
            Instance { matrix: translation([5.0, 0.0, 0.0]), color: [1.0; 4], ..Instance::identity() },
            Instance { matrix: scale([1.0, 3.0, 1.0]), color: [1.0; 4], ..Instance::identity() },
        ]);
        let m = two.bake().unwrap();
        assert_eq!(m.vertices.len(), 2 * g.vertex_count());
        unit_normals(&m);
        let (mn, mx) = m.bounds().unwrap();
        assert!((mx[0] - 6.0).abs() < 1e-4 && (mx[1] - 3.0).abs() < 1e-4 && (mn[1] + 3.0).abs() < 1e-4);
        // Non-uniform scale: normals stay orthogonal to the surface (ellipsoid).
        for s in &m.vertices[g.vertex_count()..] {
            let expected = normalize([s.position[0], s.position[1] / 9.0, s.position[2]]);
            for k in 0..3 {
                assert!((expected[k] - s.normal[k]).abs() < 1e-3);
            }
        }
        well_oriented(&m);
    }

    #[test]
    fn merge_adds_vertices_and_offsets_indices() {
        let a = Geometry::from_mesh(cube([1.0; 3], 1));
        let b = Geometry::from_mesh(plane(1.0, 1.0, 2, 2));
        let f = merge(&[&a, &b]).unwrap();
        assert_eq!(f.vertex_count(), 24 + 9);
        assert_eq!(f.mesh.triangle_count(), 12 + 8);
        valid_indices(&f.mesh);
    }

    fn one_splat_at(p: [f32; 3]) -> SplatCloud {
        let mut s = SplatCloud::new(0);
        s.push(p, [0.1; 3], [1.0, 0.0, 0.0, 0.0], 1.0, [0.0; 3], &[]);
        s
    }

    #[test]
    fn merge_keeps_vertex_colors_and_bakes_splats() {
        let colored = Geometry::from_mesh(Mesh::points(vec![Vertex::default(); 2], Some(vec![[1.0, 0.0, 0.0, 1.0]; 2])));
        let plain = Geometry::from_mesh(cube([1.0; 3], 1))
            .with_splats(Some(Rc::new(one_splat_at([1.0, 0.0, 0.0]))))
            .with_other_instances(vec![Instance::identity(), Instance { matrix: translation([0.0, 5.0, 0.0]), color: [1.0; 4], ..Instance::identity() }]);
        let f = merge(&[&plain, &colored]).unwrap();
        let c = f.mesh.vertex_colors().unwrap();
        assert_eq!(c.len(), 48 + 2);
        assert_eq!(c[0], [1.0; 4], "white for the part without colors");
        assert_eq!(c[49], [1.0, 0.0, 0.0, 1.0]);
        let s = f.splats.as_ref().unwrap();
        assert_eq!(s.positions, vec![[1.0, 0.0, 0.0], [1.0, 5.0, 0.0]], "one splat per instance, transformed");
        assert_eq!(f.instance_count(), 1);
    }

    #[test]
    fn splats_follow_helpers_and_count_in_the_bounds() {
        let g = Geometry::from_splats(one_splat_at([0.0, 4.0, 0.0]));
        assert_eq!(g.vertex_count(), 0);
        assert_eq!(g.splat_count(), 1);
        let (center, radius) = g.bounding_sphere().unwrap();
        assert_eq!((center, radius), ([0.0, 4.0, 0.0], 0.0));
        let both = Geometry::from_mesh(cube([2.0; 3], 1)).with_splats(g.splats.clone());
        assert_eq!(both.local_bounds(), Some(([-1.0; 3], [1.0, 4.0, 1.0])));
        // Transform (other instances), material and bake keep the splats.
        let moved = both.with_other_instances(vec![Instance { matrix: translation([1.0, 0.0, 0.0]), color: [1.0; 4], ..Instance::identity() }]);
        assert!(Rc::ptr_eq(moved.splats.as_ref().unwrap(), both.splats.as_ref().unwrap()));
        assert!(moved.with_material(Material::default()).splats.is_some());
        assert_eq!(moved.bake_splats().unwrap().unwrap().positions[0], [1.0, 4.0, 0.0]);
        assert!(moved != both.with_other_instances(moved.instances.clone()).with_splats(None));
        // Colors survive a bake, one copy per instance.
        let n = 24;
        let colored = Geometry::from_mesh(cube([1.0; 3], 1).with_colors(Some(vec![[0.5; 4]; n])));
        let two = colored.with_other_instances(vec![Instance::identity(); 2]);
        assert_eq!(two.bake().unwrap().vertex_colors().unwrap().len(), 2 * n);
        assert!(Mesh::points(vec![Vertex::default()], None).is_point_cloud());
        assert!(!cube([1.0; 3], 1).is_point_cloud());
    }

    #[test]
    fn smoothed_plane_normals_point_up() {
        let mut m = plane(1.0, 1.0, 3, 3);
        for s in &mut m.vertices {
            s.normal = [0.0; 3];
        }
        compute_normals(&mut m.vertices, &m.indices);
        assert!(m.vertices.iter().all(|s| (s.normal[1] - 1.0).abs() < 1e-5));
    }

    #[test]
    fn edges_are_unique() {
        let m = cube([1.0; 3], 1);
        // 12 triangles: 6 square faces of 4 sides + 1 diagonal = 5 edges, with no sharing.
        assert_eq!(m.edges().len() / 2, 6 * 5);
    }
}
