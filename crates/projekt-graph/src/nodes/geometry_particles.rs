//! 3D particles simulated on the GPU: up to a million, born on a geometry or on a simple shape,
//! with a lifetime, a speed and forces. `texture.render3d` draws them.

use super::geometry_common::{float_param, int_param, new_node, with_preview};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.particles")
            .stateful()
            // Without it, the particles are born on `shape`.
            .with_optional_input("emitter", PortType::Geometry)
            // Chain of `geometry.particle_force` and `geometry.particle_collider`.
            .with_optional_input("forces", PortType::Geometry)
            // Color over the life (left to right), texture of the sprites, mesh of each particle.
            .with_optional_input("gradient", PortType::Texture)
            .with_optional_input("sprite", PortType::Texture)
            .with_optional_input("instance", PortType::Geometry)
            // Population.
            .with_param(int_param("capacity", 100_000, 1, 1_000_000))
            // Births per second.
            .with_param(float_param("rate", 20_000.0, 0.0, 2_000_000.0))
            // Burst: rising edge above 0.5 (e.g. the attack of a kick).
            .with_param(float_param("burst", 0.0, 0.0, 1.0))
            .with_param(int_param("burst_count", 10_000, 0, 1_000_000))
            .with_param(float_param("life", 3.0, 0.02, 120.0).unit("s"))
            .with_param(float_param("life_random", 0.3, 0.0, 1.0))
            .with_param(int_param("seed", 0, 0, 100_000))
            // While true, the simulation is held empty.
            .with_param(ParamDef::new("reset", ParamValue::Bool(false)))
            // Emission. Surface (points of a cloud), or vertices.
            .with_param(ParamDef::new("emit_from", ParamValue::Int(0)).choices(2))
            // Point, sphere, box, disc.
            .with_param(ParamDef::new("shape", ParamValue::Int(1)).choices(4))
            .with_param(ParamDef::new("shape_size", ParamValue::Vec3([0.3; 3])).range(0.0, 1000.0))
            .with_param(ParamDef::new("shape_fill", ParamValue::Bool(true)))
            .with_param(float_param("position_x", 0.0, -1000.0, 1000.0))
            .with_param(float_param("position_y", 0.0, -1000.0, 1000.0))
            .with_param(float_param("position_z", 0.0, -1000.0, 1000.0))
            // Initial speed.
            .with_param(ParamDef::new("direction", ParamValue::Vec3([0.0, 1.0, 0.0])).range(-1.0, 1.0))
            .with_param(float_param("spread", 20.0, 0.0, 180.0).unit("°"))
            .with_param(float_param("speed", 1.5, -100.0, 100.0))
            .with_param(float_param("speed_random", 0.3, 0.0, 1.0))
            .with_param(float_param("normal_speed", 0.0, -100.0, 100.0))
            // Forces (accelerations, in units per second squared).
            .with_param(float_param("gravity_x", 0.0, -100.0, 100.0))
            .with_param(float_param("gravity_y", -1.0, -100.0, 100.0))
            .with_param(float_param("gravity_z", 0.0, -100.0, 100.0))
            .with_param(float_param("drag", 0.2, 0.0, 50.0))
            .with_param(float_param("noise_strength", 1.0, 0.0, 100.0))
            .with_param(float_param("noise_scale", 1.5, 0.001, 100.0))
            .with_param(float_param("noise_speed", 0.3, -100.0, 100.0))
            // Look.
            .with_param(ParamDef::new("color", ParamValue::Color([1.0, 0.45, 0.15, 0.25])))
            .with_param(float_param("inherit_color", 1.0, 0.0, 1.0))
            .with_param(float_param("intensity", 1.0, 0.0, 20.0))
            .with_param(float_param("size", 0.03, 0.0, 100.0))
            .with_param(float_param("size_random", 0.5, 0.0, 1.0))
            .with_param(float_param("size_end", 0.3, 0.0, 10.0))
            .with_param(float_param("fade_in", 0.05, 0.0, 1.0))
            .with_param(float_param("fade_out", 0.5, 0.0, 1.0))
            // Hard points, soft sprites.
            .with_param(ParamDef::new("render", ParamValue::Int(1)).choices(2))
            // Additive, alpha.
            .with_param(ParamDef::new("blend", ParamValue::Int(0)).choices(2))
            .with_param(float_param("softness", 1.0, 0.0, 1.0))
            // Over the life, on top of `color`, `size` and the gradient.
            .with_param(ParamDef::new("color_start", ParamValue::Color([1.0; 4])))
            .with_param(ParamDef::new("color_end", ParamValue::Color([1.0; 4])))
            .with_param(float_param("size_start", 1.0, 0.0, 10.0))
            // Length of the trail, in seconds of travel.
            .with_param(float_param("stretch", 0.0, 0.0, 10.0).unit("s"))
            // Mesh of `instance`: along the velocity, or as it is.
            .with_param(ParamDef::new("orient", ParamValue::Int(0)).choices(2))
            // Alpha blended sprites drawn back to front.
            .with_param(ParamDef::new("sort", ParamValue::Bool(false))),
    )
}

define_node!(definition);
