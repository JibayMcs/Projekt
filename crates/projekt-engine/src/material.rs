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
    /// 0: dielectric, 1: metal. A metal has no diffuse part and its reflections (lights and
    /// environment) take its color.
    pub metallic: f32,
    /// Distance (world units) by which the luminance of the displacement texture pushes the
    /// vertices along their normal.
    pub displacement: f32,
    pub displacement_texture: Option<wgpu::TextureView>,
    /// Extra textures `tex1` to `tex4` of the shader (`None`: an empty texture is bound).
    pub shader_textures: [Option<wgpu::TextureView>; 4],
    /// Optional WGSL body: defines `fn material(s: Surface) -> Surface` (see `docs/scene-3d.md`),
    /// or `fn material(s: Surface) -> vec4<f32>` for [`ShaderKind::Color`].
    pub shader: Option<String>,
    /// What the `material` function of [`Material::shader`] returns.
    pub shader_kind: ShaderKind,
    /// Values `p1` to `p8` of a [`ShaderKind::Color`] shader.
    pub shader_params: [f32; 8],
    /// Colors `c1` and `c2` (linear RGBA) of a [`ShaderKind::Color`] shader.
    pub shader_colors: [[f32; 4]; 2],
    /// How the mesh is drawn: shaded surface (default), wireframe or points.
    pub mode: RenderMode,
    /// Wireframe: line width in pixels.
    pub wire_width: f32,
    /// Wireframe: linear RGB color of the lines.
    pub wire_color: [f32; 3],
    /// Wireframe: true draws only the lines (the surface is see-through), false draws them over
    /// the shaded surface.
    pub wire_edges_only: bool,
    /// Points: diameter in pixels (at distance 0, see [`Material::point_attenuation`]).
    pub point_size: f32,
    /// Points: round sprites instead of squares.
    pub point_round: bool,
    /// Points: the size is divided by `1 + attenuation * distance to the camera`.
    pub point_attenuation: f32,
    /// The object hides the shadow casting lights from what lies behind it (see
    /// [`ShadowSettings`]). A wireframe drawn as edges only never casts.
    pub cast_shadows: bool,
    /// The shadows of the other objects (and its own) darken the object.
    pub receive_shadows: bool,
}

/// How a mesh is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderMode {
    /// Shaded triangles.
    #[default]
    Surface,
    /// Edges of the triangles, as lines of constant pixel width.
    Wireframe,
    /// One screen-aligned sprite per vertex.
    Points,
}

/// Contract of the `material` function of a material shader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShaderKind {
    /// `fn material(s: Surface) -> Surface`: modifies the whole surface.
    #[default]
    Surface,
    /// `fn material(s: Surface) -> vec4<f32>`: returns the base color (the lights still apply);
    /// `p1`..`p8`, `c1`, `c2` and `emissive` are available.
    Color,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            color: [1.0; 4],
            color_texture: None,
            emission: [0.0; 3],
            emission_texture: None,
            roughness: 0.5,
            metallic: 0.0,
            displacement: 0.0,
            displacement_texture: None,
            shader_textures: Default::default(),
            shader: None,
            shader_kind: ShaderKind::Surface,
            shader_params: [0.0; 8],
            shader_colors: [[1.0; 4]; 2],
            mode: RenderMode::Surface,
            wire_width: 1.0,
            wire_color: [1.0; 3],
            wire_edges_only: true,
            point_size: 4.0,
            point_round: true,
            point_attenuation: 0.0,
            cast_shadows: true,
            receive_shadows: true,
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
        write!(f, "Material(color {:?}, emission {:?}, roughness {}, metallic {})", self.color, self.emission, self.roughness, self.metallic)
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
    /// Radiates from a point inside a cone around its direction, weakens with distance.
    Spot,
}

/// Shadow map of a light. Only directional and spot lights cast shadows: a point light would
/// need a cube map (six passes per light), which the renderer does not draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowSettings {
    /// Off by default: the scenes made before the shadows render as they did.
    pub cast: bool,
    /// Side of the square shadow map, in texels.
    pub resolution: u32,
    /// Radius of the PCF filter, in texels of the shadow map (0: the 2 x 2 bilinear filter alone).
    pub softness: f32,
    /// Offset of the shaded point towards the light and along its normal, in texels of the shadow
    /// map: more removes the acne (dark stripes), too much detaches the shadow from its caster.
    pub bias: f32,
}

impl Default for ShadowSettings {
    fn default() -> Self {
        Self { cast: false, resolution: 1024, softness: 1.0, bias: 1.5 }
    }
}

/// A light of the scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub kind: LightKind,
    /// Linear RGB color already multiplied by the intensity.
    pub color: [f32; 3],
    /// Direction the rays travel (directional and spot).
    pub direction: [f32; 3],
    pub position: [f32; 3],
    /// Distance at which a point or spot light is half as intense.
    pub range: f32,
    /// Spot: half angle of the cone, in degrees.
    pub spot_angle: f32,
    /// Spot: part of the cone (0 to 1, from its edge) where the light fades out.
    pub spot_blend: f32,
    pub shadow: ShadowSettings,
}

impl Default for Light {
    fn default() -> Self {
        Self {
            kind: LightKind::Directional,
            color: [1.0; 3],
            direction: [0.0, -1.0, 0.0],
            position: [0.0; 3],
            range: 1.0,
            spot_angle: 30.0,
            spot_blend: 0.2,
            shadow: ShadowSettings::default(),
        }
    }
}

impl Light {
    /// True if the light draws a shadow map (directional and spot lights asking for one).
    pub fn casts_shadows(&self) -> bool {
        self.shadow.cast && matches!(self.kind, LightKind::Directional | LightKind::Spot)
    }
}
