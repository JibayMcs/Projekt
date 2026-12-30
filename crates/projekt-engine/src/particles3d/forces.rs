//! Forces and collisions of the 3D particles: the list built by the `geometry.particle_force` and
//! `geometry.particle_collider` nodes, carried by [`Geometry::forces`], and the shader code that
//! applies it (an [`Extension`](super::Extension) of the simulation).
//!
//! One shader holds every kind of force and of collider, and reads the list from a buffer: neither
//! a setting nor a change of kind compiles anything. Only the user code of the custom forces is
//! part of the shader ([`CustomCode`]).
//!
//! **Stability.** Springs and attractions are linear pulls towards a point: they are solved
//! together, half implicitly, with the very coefficients of the integration of the step
//! (`c1`, `c2`). Wind and velocity fields pull the velocity towards a target and are solved
//! implicitly. Both are stable for any strength and any step. The other forces are bounded.

use std::rc::Rc;

use crate::geometry::Geometry;
use crate::Context;

/// Forces of one system at most.
pub const MAX_FORCES: usize = 16;
/// Colliders of one system at most.
pub const MAX_COLLIDERS: usize = 16;
/// Velocity textures of one system at most.
pub const MAX_FIELDS: usize = 4;
/// Different custom codes of one system at most (the same code used twice counts once).
pub const MAX_CUSTOM: usize = 4;

/// Kinds of [`ForceRecord::kind`], in the order of the choices of the node.
pub(crate) const KIND_FIELD: u32 = 6;
pub(crate) const KIND_CUSTOM: u32 = 7;

/// `Force` of [`FORCES_WGSL`].
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ForceRecord {
    pub kind: u32,
    pub region: u32,
    /// Texture or custom code, given by [`ParticleForces::pack`].
    pub slot: u32,
    pub plane: u32,
    pub center: [f32; 3],
    pub strength: f32,
    /// Unit vector.
    pub axis: [f32; 3],
    pub radius: f32,
    pub half_size: [f32; 3],
    pub falloff: f32,
    pub speed: f32,
    /// Core radius (attractions, vortex), frequency (turbulence) or width (velocity field).
    pub extent: f32,
    pub noise_speed: f32,
    pub encoding: u32,
    pub values: [f32; 8],
}

/// `Collider` of [`FORCES_WGSL`].
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ColliderRecord {
    /// 0 plane, 1 sphere, 2 box.
    pub kind: u32,
    /// The free side is the inside.
    pub inside: u32,
    pub kill: u32,
    pub pad: u32,
    pub center: [f32; 3],
    pub radius: f32,
    pub half_size: [f32; 3],
    pub bounce: f32,
    /// Orthonormal axes. The normal of a plane is `y`.
    pub x: [f32; 3],
    pub friction: f32,
    pub y: [f32; 3],
    pub pad1: f32,
    pub z: [f32; 3],
    pub pad2: f32,
}

/// A force of the list.
#[derive(Clone)]
pub struct Force {
    pub(crate) record: ForceRecord,
    /// Velocity texture ([`KIND_FIELD`]).
    pub(crate) field: Option<wgpu::TextureView>,
    /// Checked user code ([`KIND_CUSTOM`]).
    pub(crate) code: Option<Rc<CustomCode>>,
}

/// Forces and colliders applied to a particle system, in the order of the chain.
#[derive(Clone, Default)]
pub struct ParticleForces {
    pub(crate) forces: Vec<Force>,
    pub(crate) colliders: Vec<ColliderRecord>,
}

const HEADER_BYTES: usize = 16;
/// Size of the `Effects` buffer.
pub(crate) const EFFECTS_BYTES: usize =
    HEADER_BYTES + MAX_FORCES * size_of::<ForceRecord>() + MAX_COLLIDERS * size_of::<ColliderRecord>();

/// A [`ParticleForces`] as the shader takes it.
pub(crate) struct Packed {
    /// The `Effects` buffer.
    pub bytes: Vec<u8>,
    pub fields: Vec<wgpu::TextureView>,
    /// Shader text of the custom forces, empty without any.
    pub custom: String,
}

impl ParticleForces {
    /// The list received on the optional input `port` of a node: empty if nothing is linked or if
    /// the upstream node has given nothing yet, an error if it is something else.
    pub(crate) fn received(ctx: &Context<'_>, port: &str) -> Result<Rc<Self>, String> {
        let Some(g) = ctx.geometry_deferred(port) else { return Ok(Rc::default()) };
        if g.particles.is_some() {
            return Err(projekt_i18n::t!("engine.particles3d.unsupported", port = port));
        }
        g.forces.clone().ok_or_else(|| projekt_i18n::t!("engine.particles3d.not_forces", port = port))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.forces.is_empty() && self.colliders.is_empty()
    }

    /// Adds a force, or says which limit it exceeds.
    pub(crate) fn push_force(&mut self, force: Force) -> Result<(), String> {
        if self.forces.len() >= MAX_FORCES {
            return Err(projekt_i18n::t!("engine.particles3d.too_many_forces", max = MAX_FORCES));
        }
        if force.field.is_some() && self.forces.iter().filter(|f| f.field.is_some()).count() >= MAX_FIELDS {
            return Err(projekt_i18n::t!("engine.particles3d.too_many_fields", max = MAX_FIELDS));
        }
        self.forces.push(force);
        if self.codes().len() > MAX_CUSTOM {
            self.forces.pop();
            return Err(projekt_i18n::t!("engine.particles3d.too_many_custom", max = MAX_CUSTOM));
        }
        Ok(())
    }

    /// Adds a collider, or says that there are too many.
    pub(crate) fn push_collider(&mut self, collider: ColliderRecord) -> Result<(), String> {
        if self.colliders.len() >= MAX_COLLIDERS {
            return Err(projekt_i18n::t!("engine.particles3d.too_many_colliders", max = MAX_COLLIDERS));
        }
        self.colliders.push(collider);
        Ok(())
    }

    /// The different custom codes, in order.
    fn codes(&self) -> Vec<&Rc<CustomCode>> {
        let mut codes: Vec<&Rc<CustomCode>> = Vec::new();
        for code in self.forces.iter().filter_map(|f| f.code.as_ref()) {
            if !codes.iter().any(|c| c.source == code.source) {
                codes.push(code);
            }
        }
        codes
    }

    pub(crate) fn pack(&self) -> Packed {
        let codes = self.codes();
        let mut fields = Vec::new();
        let mut records = [ForceRecord::default(); MAX_FORCES];
        for (record, force) in records.iter_mut().zip(&self.forces) {
            *record = force.record;
            // A slot beyond the last one: the force has nothing to read and does nothing.
            record.slot = u32::MAX;
            if let Some(view) = &force.field {
                record.slot = fields.len() as u32;
                fields.push(view.clone());
            } else if let Some(code) = &force.code {
                record.slot = codes.iter().position(|c| c.source == code.source).unwrap_or(MAX_CUSTOM) as u32;
            }
        }
        let mut colliders = [ColliderRecord::default(); MAX_COLLIDERS];
        colliders[..self.colliders.len()].copy_from_slice(&self.colliders);
        let mut bytes = Vec::with_capacity(EFFECTS_BYTES);
        bytes.extend_from_slice(bytemuck::cast_slice(&[self.forces.len() as u32, self.colliders.len() as u32, 0, 0]));
        bytes.extend_from_slice(bytemuck::cast_slice(&records));
        bytes.extend_from_slice(bytemuck::cast_slice(&colliders));

        let mut custom = String::new();
        if !codes.is_empty() {
            let mut cases = String::new();
            for (slot, code) in codes.iter().enumerate() {
                custom.push_str(&code.renamed(slot));
                custom.push('\n');
                cases.push_str(&format!("        case {slot}u: {{ return {}(p); }}\n", prefixed(slot, "force")));
            }
            custom.push_str(&format!(
                "fn custom_force(slot: u32, p: Particle) -> vec3<f32> {{\n    switch slot {{\n{cases}        default: {{ return vec3<f32>(0.0); }}\n    }}\n}}\n"
            ));
        }
        Packed { bytes, fields, custom }
    }

    /// The value of the output of a node.
    pub(crate) fn into_geometry(self) -> Rc<Geometry> {
        Rc::new(Geometry::from_forces(Rc::new(self)))
    }

    pub(crate) fn info(&self) -> String {
        projekt_i18n::t!("engine.particles3d.forces_info", forces = self.forces.len(), colliders = self.colliders.len())
    }
}

// ---------------------------------------------------------------------------------------------
// Custom code

/// User code of a custom force. Several of them share one shader module: each one gets its own
/// names there (see [`CustomCode::renamed`]).
#[derive(Debug, PartialEq)]
pub(crate) struct CustomCode {
    pub source: String,
    /// Byte ranges of the uses of the names the code declares at module level.
    names: Vec<(usize, usize)>,
}

/// What a custom code may not contain, with its byte offset.
#[derive(Debug, PartialEq)]
pub(crate) struct Forbidden {
    pub word: String,
    pub offset: usize,
}

fn prefixed(slot: usize, name: &str) -> String {
    format!("projekt_f{slot}_{name}")
}

/// Identifiers and single punctuation characters of WGSL, without comments nor numbers.
fn words(source: &str) -> Vec<(usize, &str)> {
    let b = source.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < source.len() {
        let rest = &source[i..];
        let c = rest.chars().next().expect("a character");
        let length = if rest.starts_with("//") {
            rest.find(['\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}']).unwrap_or(rest.len())
        } else if rest.starts_with("/*") {
            // Block comments nest.
            let (mut depth, mut k) = (1, 2);
            while depth > 0 && i + k < b.len() {
                match (b[i + k], b.get(i + k + 1)) {
                    (b'/', Some(b'*')) => (depth, k) = (depth + 1, k + 2),
                    (b'*', Some(b'/')) => (depth, k) = (depth - 1, k + 2),
                    _ => k += 1,
                }
            }
            k
        } else if c.is_ascii_digit() {
            // `1.5e3f`, `0xFFu`: letters that are not a name. `1.xx` does not exist in WGSL.
            rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '.')).unwrap_or(rest.len())
        } else if c.is_alphabetic() || c == '_' {
            let n = rest.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(rest.len());
            out.push((i, &rest[..n]));
            n
        } else {
            if !c.is_whitespace() {
                out.push((i, &rest[..c.len_utf8()]));
            }
            c.len_utf8()
        };
        i += length;
    }
    out
}

impl CustomCode {
    /// Reads the names declared by `source`, already accepted by the shader compiler.
    pub(crate) fn new(source: &str) -> Result<Self, Forbidden> {
        let words = words(source);
        let word = |i: usize| words.get(i).map_or("", |w| w.1);
        let mut declared = std::collections::HashSet::new();
        // Members of the structures: declared inside braces, they keep their name.
        let mut members = std::collections::HashSet::new();
        let (mut depth, mut in_struct) = (0usize, false);
        for (i, &(offset, w)) in words.iter().enumerate() {
            let attribute = i > 0 && word(i - 1) == "@";
            // A module shared with the simulation: neither directive, resource nor entry point.
            let forbidden = match w {
                "enable" | "requires" | "override" | "workgroup" => true,
                "diagnostic" => !attribute,
                "group" | "binding" | "compute" | "vertex" | "fragment" => attribute,
                _ => w.starts_with("projekt_"),
            };
            if forbidden {
                return Err(Forbidden { word: w.to_string(), offset });
            }
            match w {
                "{" => depth += 1,
                "}" => {
                    depth = depth.saturating_sub(1);
                    in_struct &= depth > 0;
                }
                "fn" | "struct" | "alias" | "const" if depth == 0 => {
                    declared.insert(word(i + 1));
                    in_struct = w == "struct";
                }
                "var" if depth == 0 => {
                    let mut name = i + 1;
                    if word(name) == "<" {
                        while !matches!(word(name), ">" | "") {
                            name += 1;
                        }
                        name += 1;
                    }
                    declared.insert(word(name));
                }
                ":" if in_struct && depth == 1 && i > 0 => {
                    members.insert(i - 1);
                }
                _ => {}
            }
        }
        // Every other use of a declared name is renamed, a local that hides it included.
        let names = words
            .iter()
            .enumerate()
            .filter(|(i, (_, w))| declared.contains(w) && !members.contains(i) && (*i == 0 || !matches!(word(i - 1), "." | "@")))
            .map(|(_, (offset, w))| (*offset, w.len()))
            .collect();
        Ok(Self { source: source.to_string(), names })
    }

    /// The code with the names it declares made proper to `slot`.
    fn renamed(&self, slot: usize) -> String {
        let mut out = String::with_capacity(self.source.len() + self.names.len() * 12);
        let mut done = 0;
        for &(offset, length) in &self.names {
            out.push_str(&self.source[done..offset]);
            out.push_str(&prefixed(slot, &self.source[offset..offset + length]));
            done = offset + length;
        }
        out.push_str(&self.source[done..]);
        out
    }
}

/// What the custom code can use, besides `Particle` (and the functions of
/// [`NOISE_WGSL`](super::NOISE_WGSL)).
pub(crate) const CUSTOM_PRELUDE: &str = r#"
var<private> time: f32;
var<private> dt: f32;
var<private> origin: vec3<f32>;
var<private> center: vec3<f32>;
var<private> axis: vec3<f32>;
var<private> p1: f32;
var<private> p2: f32;
var<private> p3: f32;
var<private> p4: f32;
var<private> p5: f32;
var<private> p6: f32;
var<private> p7: f32;
var<private> p8: f32;
// A number in [0, 1) drawn from `n`.
fn random(n: u32) -> f32 { return f32(pcg(n) >> 8u) / 16777216.0; }
// Noise without sink nor source, around -1 to 1.
fn noise(q: vec3<f32>) -> vec3<f32> { return curl(q, 0u); }
"#;

/// Stands for the custom forces when there is none.
pub(crate) const NO_CUSTOM: &str = "fn custom_force(slot: u32, p: Particle) -> vec3<f32> { return vec3<f32>(0.0); }\n";

/// The functions of the extension. `EFFECTS` and `FIELD0` to `FIELD3` are replaced by bindings,
/// see [`forces_wgsl`].
const FORCES_WGSL: &str = r#"
struct Force {
    // 0 point, 1 line, 2 vortex, 3 wind, 4 turbulence, 5 spring, 6 velocity texture, 7 custom.
    kind: u32,
    // 0 everywhere, 1 sphere, 2 cylinder around the axis, 3 box.
    zone: u32,
    slot: u32,
    // Plane of the texture: 0 XY, 1 XZ, 2 ZY.
    plane: u32,
    center: vec3<f32>,
    strength: f32,
    axis: vec3<f32>,
    radius: f32,
    half_size: vec3<f32>,
    falloff: f32,
    speed: f32,
    extent: f32,
    noise_speed: f32,
    encoding: u32,
    values: array<vec4<f32>, 2>,
};
struct Collider {
    kind: u32,
    inside: u32,
    kill: u32,
    pad: u32,
    center: vec3<f32>,
    radius: f32,
    half_size: vec3<f32>,
    bounce: f32,
    x: vec3<f32>,
    friction: f32,
    y: vec3<f32>,
    pad1: f32,
    z: vec3<f32>,
    pad2: f32,
};
struct Effects {
    force_count: u32,
    collider_count: u32,
    pad0: u32,
    pad1: u32,
    forces: array<Force, 16>,
    colliders: array<Collider, 16>,
};
@group(0) @binding(EFFECTS) var<storage, read> effects: Effects;
@group(0) @binding(FIELD0) var field0: texture_2d<f32>;
@group(0) @binding(FIELD1) var field1: texture_2d<f32>;
@group(0) @binding(FIELD2) var field2: texture_2d<f32>;
@group(0) @binding(FIELD3) var field3: texture_2d<f32>;

const MAX_SPEED: f32 = 100000.0;
const MAX_CUSTOM_ACCELERATION: f32 = 1000000.0;
// Depth below which a particle still counts as on the surface.
const SKIN: f32 = 0.00001;

// Tested on the bits: a comparison may be optimized away.
fn finite(v: vec3<f32>) -> bool {
    return all((bitcast<vec3<u32>>(v) & vec3<u32>(0x7fffffffu)) < vec3<u32>(0x7f800000u));
}

fn at_most(v: vec3<f32>, limit: f32) -> vec3<f32> {
    // The largest component first: the square of a huge one overflows.
    let largest = max(abs(v.x), max(abs(v.y), abs(v.z)));
    if largest <= limit * 0.5 { return v; }
    let unit = v / largest;
    return unit * min(largest, limit / length(unit));
}

// Share of the strength at `q`: 1 inside the zone, fading to 0 at its edge, 0 outside.
fn influence(f: Force, q: vec3<f32>) -> f32 {
    let d = q - f.center;
    var t = 0.0;
    switch f.zone {
        case 1u: { t = length(d) / f.radius; }
        case 2u: { t = length(d - f.axis * dot(d, f.axis)) / f.radius; }
        case 3u: {
            let r = abs(d) / f.half_size;
            t = max(r.x, max(r.y, r.z));
        }
        default: { return 1.0; }
    }
    if t >= 1.0 { return 0.0; }
    if f.falloff <= 0.0 { return 1.0; }
    let s = min((1.0 - t) / f.falloff, 1.0);
    return s * s * (3.0 - 2.0 * s);
}

// Velocity read in the texture of `f` for a particle at `q`; w: 0 outside of the image.
fn field_velocity(f: Force, q: vec3<f32>) -> vec4<f32> {
    var texel = vec2<f32>(1.0);
    switch f.slot {
        case 0u: { texel = vec2<f32>(textureDimensions(field0)); }
        case 1u: { texel = vec2<f32>(textureDimensions(field1)); }
        case 2u: { texel = vec2<f32>(textureDimensions(field2)); }
        case 3u: { texel = vec2<f32>(textureDimensions(field3)); }
        default: { return vec4<f32>(0.0); }
    }
    var right = vec3<f32>(1.0, 0.0, 0.0);
    var up = vec3<f32>(0.0, 1.0, 0.0);
    if f.plane == 1u { up = vec3<f32>(0.0, 0.0, -1.0); }
    if f.plane == 2u { right = vec3<f32>(0.0, 0.0, -1.0); }
    let size = vec2<f32>(f.extent, f.extent * texel.y / texel.x);
    let d = q - f.center;
    let uv = vec2<f32>(0.5 + dot(d, right) / size.x, 0.5 - dot(d, up) / size.y);
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) { return vec4<f32>(0.0); }
    var raw = vec2<f32>(0.0);
    switch f.slot {
        case 0u: { raw = textureSampleLevel(field0, smp, uv, 0.0).xy; }
        case 1u: { raw = textureSampleLevel(field1, smp, uv, 0.0).xy; }
        case 2u: { raw = textureSampleLevel(field2, smp, uv, 0.0).xy; }
        default: { raw = textureSampleLevel(field3, smp, uv, 0.0).xy; }
    }
    // The encodings of texture.fluid and texture.optical_flow, y downwards.
    var v = raw * size;
    switch f.encoding {
        case 0u: { v = (raw - 0.5) * 120.0 * size.y; }
        case 1u: { v = raw * 60.0 / (8.0 * texel) * size; }
        case 2u: { v = raw * 60.0 * size; }
        default: {}
    }
    let velocity = (right * v.x - up * v.y) * f.speed;
    if !finite(velocity) { return vec4<f32>(0.0); }
    return vec4<f32>(at_most(velocity, MAX_SPEED), 1.0);
}

fn external_acceleration(p: Particle, birth: vec3<f32>, base: vec3<f32>, now: f32, step: f32, c1: f32, c2: f32) -> vec3<f32> {
    // Sum of the forces, once the springs K (x - rest) and the damping are set apart.
    var push = base;
    var k0 = vec3<f32>(0.0);
    var k1 = vec3<f32>(0.0);
    var k2 = vec3<f32>(0.0);
    var damping = 0.0;
    // Stiffer springs behave the same over a step, and would only cost precision below.
    let stiffest = 10000.0 / max(c2, 1e-12);
    for (var i = 0u; i < min(effects.force_count, 16u); i = i + 1u) {
        let f = effects.forces[i];
        let w = f.strength * influence(f, p.position);
        if w == 0.0 { continue; }
        switch f.kind {
            case 0u, 1u, 5u: {
                var d = p.position - f.center;
                // The spring acts along every direction, but for the axis of a line.
                var free = vec3<f32>(0.0);
                if f.kind == 1u {
                    free = f.axis;
                    d = d - free * dot(d, free);
                }
                if f.kind == 5u { d = p.position - birth; }
                // An attraction of constant strength is a spring as weak as it is long.
                var k = w;
                if f.kind != 5u { k = w / max(length(d), f.extent); }
                if k > 0.0 {
                    k = min(k, stiffest);
                    k0 = k0 + k * (vec3<f32>(1.0, 0.0, 0.0) - free * free.x);
                    k1 = k1 + k * (vec3<f32>(0.0, 1.0, 0.0) - free * free.y);
                    k2 = k2 + k * (vec3<f32>(0.0, 0.0, 1.0) - free * free.z);
                }
                push = push - k * d;
            }
            case 2u: {
                let d = p.position - f.center;
                let r = d - f.axis * dot(d, f.axis);
                push = push + cross(f.axis, r) / max(length(r), f.extent) * w;
            }
            case 3u: {
                damping = damping + abs(w);
                push = push + f.axis * (f.speed * w);
            }
            case 4u: {
                let q = p.position * f.extent + vec3<f32>(0.55, 0.31, 0.77) * (now * f.noise_speed);
                push = push + curl(q, u.seed + i + 1u) * w;
            }
            case 6u: {
                let v = field_velocity(f, p.position);
                damping = damping + abs(w) * v.w;
                push = push + v.xyz * w;
            }
            case 7u: {
                time = now;
                dt = step;
                origin = birth;
                center = f.center;
                axis = f.axis;
                p1 = f.values[0].x;
                p2 = f.values[0].y;
                p3 = f.values[0].z;
                p4 = f.values[0].w;
                p5 = f.values[1].x;
                p6 = f.values[1].y;
                p7 = f.values[1].z;
                p8 = f.values[1].w;
                let a = custom_force(f.slot, p);
                if finite(a) { push = push + at_most(a, MAX_CUSTOM_ACCELERATION) * w; }
            }
            default: {}
        }
    }
    let v = p.velocity;
    push = push - damping * v;
    let diagonal = 1.0 + damping * c1;
    if k0.x + k1.y + k2.z <= 0.0 { return push / diagonal; }
    // (diagonal + K c2 / 2) a = push - K v c1 / 2: symmetric, its eigenvalues are at least 1.
    push = push - (k0 * v.x + k1 * v.y + k2 * v.z) * (0.5 * c1);
    let m0 = vec3<f32>(diagonal, 0.0, 0.0) + k0 * (0.5 * c2);
    let m1 = vec3<f32>(0.0, diagonal, 0.0) + k1 * (0.5 * c2);
    let m2 = vec3<f32>(0.0, 0.0, diagonal) + k2 * (0.5 * c2);
    let r0 = cross(m1, m2);
    let r1 = cross(m2, m0);
    let r2 = cross(m0, m1);
    return vec3<f32>(dot(r0, push), dot(r1, push), dot(r2, push)) / max(dot(m0, r0), 1.0);
}

fn to_local(c: Collider, q: vec3<f32>) -> vec3<f32> {
    let d = q - c.center;
    return vec3<f32>(dot(d, c.x), dot(d, c.y), dot(d, c.z));
}
fn to_world(c: Collider, n: vec3<f32>) -> vec3<f32> { return c.x * n.x + c.y * n.y + c.z * n.z; }

// Normal of the closest surface, towards the free side, and distance to it: negative in the solid.
fn surface(c: Collider, q: vec3<f32>) -> vec4<f32> {
    var s = vec4<f32>(0.0, 1.0, 0.0, q.y);
    if c.kind == 1u {
        let r = length(q);
        s = vec4<f32>(select(vec3<f32>(0.0, 1.0, 0.0), q / max(r, 1e-12), r > 1e-12), r - c.radius);
    }
    if c.kind == 2u {
        let e = abs(q) - c.half_size;
        let side = select(vec3<f32>(-1.0), vec3<f32>(1.0), q >= vec3<f32>(0.0));
        let out = max(e, vec3<f32>(0.0));
        let distance = length(out);
        if distance > 1e-12 {
            s = vec4<f32>(out / distance * side, distance);
        } else if e.x > e.y && e.x > e.z {
            s = vec4<f32>(side.x, 0.0, 0.0, e.x);
        } else if e.y > e.z {
            s = vec4<f32>(0.0, side.y, 0.0, e.y);
        } else {
            s = vec4<f32>(0.0, 0.0, side.z, e.z);
        }
    }
    return select(s, -s, c.inside == 1u);
}

// Where the segment from `a` to `b` enters the solid: normal there, and part of the segment
// before it (2 if it does not).
fn crossing(c: Collider, a: vec3<f32>, b: vec3<f32>) -> vec4<f32> {
    let none = vec4<f32>(0.0, 0.0, 0.0, 2.0);
    let start = surface(c, a);
    let end = surface(c, b);
    let enters = end.w < -SKIN;
    if start.w <= 0.0 { return select(none, vec4<f32>(start.xyz, 0.0), enters); }
    // Only a sphere or a box seen from the outside can be crossed from side to side.
    let convex = c.inside == 0u && c.kind != 0u;
    if !enters && !convex { return none; }
    if c.kind == 0u { return vec4<f32>(start.xyz, start.w / (start.w - end.w)); }
    let d = b - a;
    if c.kind == 1u {
        let aa = dot(d, d);
        let ab = dot(a, d);
        let root = ab * ab - aa * (dot(a, a) - c.radius * c.radius);
        if aa < 1e-20 || root <= 0.0 { return none; }
        let t = (-ab + select(-sqrt(root), sqrt(root), c.inside == 1u)) / aa;
        if t < 0.0 || t >= 1.0 { return none; }
        return vec4<f32>(surface(c, a + d * t).xyz, t);
    }
    let direction = select(vec3<f32>(-1.0), vec3<f32>(1.0), d >= vec3<f32>(0.0));
    let slope = max(abs(d), vec3<f32>(1e-20)) * direction;
    let near = (-c.half_size * direction - a) / slope;
    let far = (c.half_size * direction - a) / slope;
    let first = max(near.x, max(near.y, near.z));
    let last = min(far.x, min(far.y, far.z));
    if c.inside == 1u {
        let hit = vec3<f32>(far.xyz <= vec3<f32>(last));
        return vec4<f32>(normalize(-direction * hit), clamp(last, 0.0, 1.0));
    }
    if first > last || first < 0.0 || first >= 1.0 { return none; }
    let hit = vec3<f32>(near.xyz >= vec3<f32>(first));
    return vec4<f32>(normalize(-direction * hit), first);
}

// Slows the slide by the friction of a contact that changed the normal speed by `impulse`.
fn rub(slide: vec3<f32>, friction: f32, impulse: f32) -> vec3<f32> {
    let speed = length(slide);
    if speed <= friction * impulse { return vec3<f32>(0.0); }
    return slide * (1.0 - friction * impulse / speed);
}

fn resolve_collisions(p: ptr<function, Particle>, before: Particle, step: f32) {
    let count = min(effects.collider_count, 16u);
    if count > 0u && step > 0.0 && finite((*p).position) && finite((*p).velocity) {
        // Constant over the step.
        let a = ((*p).velocity - before.velocity) / step;
        var from_position = before.position;
        var from_velocity = before.velocity;
        var left = step;
        // From one contact to the next.
        for (var bounce = 0u; bounce < 4u; bounce = bounce + 1u) {
            var first = vec4<f32>(0.0, 0.0, 0.0, 2.0);
            var which = 0u;
            for (var i = 0u; i < count; i = i + 1u) {
                let c = effects.colliders[i];
                let hit = crossing(c, to_local(c, from_position), to_local(c, (*p).position));
                if hit.w < first.w {
                    first = vec4<f32>(to_world(c, hit.xyz), hit.w);
                    which = i;
                }
            }
            if first.w > 1.0 { break; }
            let c = effects.colliders[which];
            if c.kill == 1u {
                (*p).life = 0.0;
                return;
            }
            let n = first.xyz;
            var contact = mix(from_position, (*p).position, first.w);
            let here = surface(c, to_local(c, contact));
            contact = contact - n * min(here.w, 0.0);
            // Speed and instant of the contact, exact for a constant acceleration.
            let height = max(dot(n, from_position - contact), 0.0);
            let falling = dot(n, from_velocity);
            let impact = sqrt(max(falling * falling - 2.0 * dot(a, n) * height, 0.0));
            var elapsed = left * first.w;
            if impact - falling > 1e-9 { elapsed = clamp(2.0 * height / (impact - falling), 0.0, left); }
            var arrival = from_velocity + a * elapsed;
            let path = from_position + from_velocity * elapsed + a * (0.5 * elapsed * elapsed);
            contact = path + n * dot(n, contact - path);
            // Already leaving the solid: only put back on its surface.
            var rebound = falling;
            var slide = arrival - n * dot(n, arrival);
            if falling <= 0.0 || height > 0.0 {
                rebound = impact * c.bounce;
                slide = rub(slide, c.friction, impact + rebound);
            }
            left = left - elapsed;
            from_position = contact;
            from_velocity = slide + n * rebound;
            var position = contact + from_velocity * left + a * (0.5 * left * left);
            var velocity = from_velocity + a * left;
            // Falls back at once: rests on the surface.
            let depth = dot(n, position - contact);
            let sinking = dot(n, velocity);
            if depth < 0.0 {
                position = position - n * depth;
                if sinking < 0.0 {
                    velocity = rub(velocity - n * sinking, c.friction, -sinking);
                }
            }
            (*p).position = position;
            (*p).velocity = velocity;
        }
    }
    // Never left inside a solid: a corner, or a collider that moved over the particle.
    for (var k = 0u; k < 2u * count; k = k + 1u) {
        let c = effects.colliders[k % count];
        let s = surface(c, to_local(c, (*p).position));
        if s.w >= 0.0 { continue; }
        if c.kill == 1u && s.w < -SKIN {
            (*p).life = 0.0;
            return;
        }
        let n = to_world(c, s.xyz);
        (*p).position = (*p).position - n * s.w;
        (*p).velocity = (*p).velocity - n * min(dot(n, (*p).velocity), 0.0);
    }
    let limited = at_most((*p).velocity, MAX_SPEED);
    if finite((*p).position) && finite((*p).velocity) && finite(limited) && all(abs((*p).position) < vec3<f32>(1e9)) {
        (*p).velocity = limited;
    } else {
        // Lost: dead, with harmless values.
        (*p).position = vec3<f32>(0.0);
        (*p).velocity = vec3<f32>(0.0);
        (*p).life = 0.0;
    }
}
"#;

/// Code of the extension, whose resources start at `binding`: the effects, then the textures.
pub(crate) fn forces_wgsl(binding: u32) -> String {
    let mut code = FORCES_WGSL.replace("EFFECTS)", &format!("{binding})"));
    for i in 0..MAX_FIELDS as u32 {
        code = code.replace(&format!("FIELD{i})"), &format!("{})", binding + 1 + i));
    }
    format!("{CUSTOM_PRELUDE}{code}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_of_a_custom_code_become_proper_to_its_slot() {
        let source = "// fn force /* no */\nstruct Wave { scale: f32, axis: vec3<f32> }\nconst scale = 2.0e1;\nvar<private> count: u32;\n/* fn /* nested */ force */\nfn force(p: Particle) -> vec3<f32> {\n    var w: Wave;\n    w.scale = scale;\n    count = 1u;\n    let force = p.position;\n    return force * w.scale;\n}\n";
        let code = CustomCode::new(source).unwrap();
        let renamed = code.renamed(2);
        assert_eq!(
            renamed,
            "// fn force /* no */\nstruct projekt_f2_Wave { scale: f32, axis: vec3<f32> }\nconst projekt_f2_scale = 2.0e1;\nvar<private> projekt_f2_count: u32;\n/* fn /* nested */ force */\nfn projekt_f2_force(p: Particle) -> vec3<f32> {\n    var w: projekt_f2_Wave;\n    w.scale = projekt_f2_scale;\n    projekt_f2_count = 1u;\n    let projekt_f2_force = p.position;\n    return projekt_f2_force * w.scale;\n}\n"
        );
    }

    #[test]
    fn a_custom_code_cannot_touch_the_module_it_shares() {
        for (source, word) in [
            ("enable f16;\n", "enable"),
            ("fn f() {}\n@group(0) @binding(9) var t: texture_2d<f32>;", "group"),
            ("@compute @workgroup_size(1) fn main() {}", "compute"),
            ("var<workgroup> w: u32;", "workgroup"),
            ("fn projekt_f0_force() {}", "projekt_f0_force"),
        ] {
            let found = CustomCode::new(source).unwrap_err();
            assert_eq!((found.word.as_str(), found.offset), (word, source.find(word).unwrap()));
        }
        // The same words as names, or in comments, are harmless.
        assert!(CustomCode::new("// enable\nfn force(p: Particle) -> vec3<f32> { let group = 1.0; return vec3<f32>(group); }").is_ok());
    }

    #[test]
    fn the_records_have_the_size_of_the_shader() {
        assert_eq!((size_of::<ForceRecord>(), size_of::<ColliderRecord>()), (112, 96));
        assert_eq!(ParticleForces::default().pack().bytes.len(), EFFECTS_BYTES);
    }
}
