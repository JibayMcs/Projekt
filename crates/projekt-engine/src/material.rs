//! Materials and lights of the 3D scene: what the `geometry.material` and
//! `geometry.light` nodes carry down to the `texture.render3d` node. They are `Geometry`
//! port values (see [`crate::Geometry`]): a material is set on a geometry, a
//! light is an empty geometry.

/// Material of an object. The textures are the views of the Texture nodes connected to the Material node.
#[derive(Clone)]
pub struct Material {
    /// Linear RGBA base color (multiplied by the color texture and by the color
    /// of each instance). Alpha is unused: objects are opaque.
    pub color: [f32; 4],
    pub color_texture: Option<wgpu::TextureView>,
    /// RGB emission already multiplied by the intensity; the emission texture modulates it.
    pub emission: [f32; 3],
    pub emission_texture: Option<wgpu::TextureView>,
    /// 0: glossy (sharp, strong highlight), 1: matte (no highlight).
    pub roughness: f32,
    /// Distance (world units) by which the luminance of the displacement texture pushes the
    /// vertices along their normal.
    pub displacement: f32,
    pub displacement_texture: Option<wgpu::TextureView>,
    /// Optional WGSL body: defines `fn material(s: Surface) -> Surface` (see `docs/scene-3d.md`).
    pub shader: Option<String>,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: [1.0; 4],
            color_texture: None,
            emission: [0.0; 3],
            emission_texture: None,
            roughness: 0.5,
            displacement: 0.0,
            displacement_texture: None,
            shader: None,
        }
    }
}

impl Material {
    /// True if the object emits light (it then feeds the glow).
    pub fn emits(&self) -> bool {
        self.emission.iter().any(|&c| c > 0.0)
    }
}

impl std::fmt::Debug for Material {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Materiau(couleur {:?}, émission {:?}, rugosité {})", self.color, self.emission, self.roughness)
    }
}

/// Kind of a light.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightKind {
    /// Lights everything, without direction.
    Ambient,
    /// Parallel rays (the sun).
    Directional,
    /// Radiates from a point, weakens with distance.
    Point,
}

/// A light of the scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub kind: LightKind,
    /// Linear RGB color already multiplied by the intensity.
    pub color: [f32; 3],
    /// Direction the rays travel (directional).
    pub direction: [f32; 3],
    pub position: [f32; 3],
    /// Distance at which a point light is half as intense.
    pub range: f32,
}
