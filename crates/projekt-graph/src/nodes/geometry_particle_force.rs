//! A force of the 3D particles: attraction, vortex, wind, turbulence, spring, velocity texture or
//! user code. The nodes are chained by `forces`, up to the `forces` input of `geometry.particles`.

use super::geometry_common::{OUTPUT, float_param};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Code of the custom force of a new node, used once `type` asks for it.
const DEFAULT_CODE: &str = "// Acceleration of a particle: ripples that spread from the center.
// p.position, p.velocity, p.age, p.life, p.size, p.id; time, dt, origin (birth position), center,
// axis, p1 to p8; random(n: u32) -> f32, noise(q: vec3<f32>) -> vec3<f32>.
fn force(p: Particle) -> vec3<f32> {
    let distance = length(p.position - center);
    return axis * sin(distance * (6.0 + p1) - time * (4.0 + p2));
}
";

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("geometry.particle_force", "geometry")
        .with_optional_input("forces", PortType::Geometry)
        // Velocity field, for the type that reads one.
        .with_optional_input("field", PortType::Texture)
        .with_output(OUTPUT, PortType::Geometry)
        // Point, line, vortex, wind, turbulence, spring to the birth position, velocity texture, code.
        .with_param(ParamDef::new("type", ParamValue::Int(0)).choices(8))
        // Negative: repels, turns or blows the other way. 0: no effect.
        .with_param(float_param("strength", 3.0, -1000.0, 1000.0))
        .with_param(float_param("position_x", 0.0, -1000.0, 1000.0))
        .with_param(float_param("position_y", 0.0, -1000.0, 1000.0))
        .with_param(float_param("position_z", 0.0, -1000.0, 1000.0))
        .with_param(ParamDef::new("axis", ParamValue::Vec3([0.0, 1.0, 0.0])).range(-1.0, 1.0))
        // Zone of influence: everywhere, sphere, cylinder around the axis, box.
        .with_param(ParamDef::new("zone", ParamValue::Int(0)).choices(4))
        .with_param(float_param("radius", 1.0, 0.001, 1000.0))
        .with_param(ParamDef::new("zone_size", ParamValue::Vec3([2.0; 3])).range(0.001, 1000.0))
        // Share of the zone over which the strength fades to its edge.
        .with_param(float_param("falloff", 0.5, 0.0, 1.0))
        // Radius under which an attraction or a vortex weakens down to zero.
        .with_param(float_param("core", 0.1, 0.001, 100.0))
        // Speed of the wind, scale of the velocities of the texture.
        .with_param(float_param("speed", 1.0, -1000.0, 1000.0))
        .with_param(float_param("noise_scale", 1.5, 0.001, 100.0))
        .with_param(float_param("noise_speed", 0.3, -100.0, 100.0))
        // Front (XY), ground (XZ), side (ZY).
        .with_param(ParamDef::new("field_plane", ParamValue::Int(0)).choices(3))
        .with_param(float_param("field_width", 4.0, 0.001, 1000.0))
        // Those of `texture.fluid`.
        .with_param(ParamDef::new("field_encoding", ParamValue::Int(0)).choices(4))
        .with_param(ParamDef::new("code", ParamValue::Text(DEFAULT_CODE.into())));
    for i in 1..=8 {
        def = def.with_param(ParamDef::new(&format!("p{i}"), ParamValue::Float(0.0)));
    }
    def
}

define_node!(definition);
