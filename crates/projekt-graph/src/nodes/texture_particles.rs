//! GPU particles: up to a million particles emitted from the luminance of a texture.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn float_param(id: &str, default: f32, min: f32, max: f32) -> ParamDef {
    ParamDef::new(id, ParamValue::Float(default)).range(min, max)
}

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.particles", "texture").stateful()
        .with_input("emission", PortType::Texture)
        .with_optional_input("field", PortType::Texture)
        .with_output("output", PortType::Texture)
        // Population and emission.
        .with_param(ParamDef::new("count", ParamValue::Int(100_000)).range(1000.0, 1_000_000.0))
        .with_param(float_param("rate", 30_000.0, 0.0, 2_000_000.0))
        .with_param(float_param("threshold", 0.05, 0.0, 0.99))
        .with_param(float_param("contrast", 1.0, 0.1, 8.0))
        .with_param(float_param("life", 3.0, 0.05, 30.0).unit("s"))
        .with_param(float_param("life_random", 0.3, 0.0, 1.0))
        .with_param(float_param("speed", 0.05, 0.0, 2.0))
        .with_param(float_param("speed_random", 0.5, 0.0, 1.0))
        // Forces.
        .with_param(float_param("noise_strength", 0.3, 0.0, 5.0))
        .with_param(float_param("noise_scale", 2.0, 0.1, 20.0))
        .with_param(float_param("noise_speed", 0.3, -5.0, 5.0))
        .with_param(float_param("gravity_x", 0.0, -3.0, 3.0))
        .with_param(float_param("gravity_y", 0.0, -3.0, 3.0))
        .with_param(float_param("attractor_x", 0.5, 0.0, 1.0))
        .with_param(float_param("attractor_y", 0.5, 0.0, 1.0))
        .with_param(float_param("attraction", 0.0, -5.0, 5.0))
        .with_param(float_param("trail", 0.5, 0.0, 10.0))
        .with_param(float_param("force_field", 1.0, -10.0, 10.0))
        .with_param(float_param("field_offset", 0.0, 0.0, 1.0))
        // Explosion : front montant au-dessus de 0,5 (ex. attaque d'un kick).
        .with_param(float_param("explosion", 0.0, 0.0, 1.0))
        .with_param(
            ParamDef::new("explosion_count", ParamValue::Int(50_000)).range(0.0, 1_000_000.0),
        )
        .with_param(float_param("explosion_speed", 0.6, 0.0, 4.0))
        // Rendu.
        .with_param(ParamDef::new("render", ParamValue::Int(1)).choices(2))
        .with_param(float_param("start_size", 4.0, 1.0, 64.0))
        .with_param(float_param("end_size", 2.0, 1.0, 64.0))
        .with_param(float_param("fade_in", 0.1, 0.0, 1.0))
        .with_param(float_param("fade_out", 0.5, 0.0, 1.0))
        .with_param(float_param("intensity", 0.6, 0.0, 20.0))
}

define_node!(definition);
