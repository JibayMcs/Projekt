//! Gray-Scott reaction-diffusion on the GPU: two reagents whose interaction grows living
//! patterns (coral, spots, mazes, waves, dividing cells).
//!
//! Both inputs are optional. `seed` injects the second reagent according to its luminance;
//! without it the simulation starts from a few random seeds. `modulation` varies feed (red) and
//! kill (green) across the image, 0.5 leaving them unchanged.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn float_param(id: &str, default: f32, min: f32, max: f32) -> ParamDef {
    ParamDef::new(id, ParamValue::Float(default)).range(min, max)
}

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.reaction_diffusion", "texture").stateful()
        .with_optional_input("seed", PortType::Texture)
        .with_optional_input("modulation", PortType::Texture)
        .with_output("output", PortType::Texture)
        // Custom, coral, spots, maze, waves, mitosis. A preset replaces feed and kill.
        .with_param(ParamDef::new("preset", ParamValue::Int(1)).choices(6))
        .with_param(float_param("feed", 0.0545, 0.0, 0.1))
        .with_param(float_param("kill", 0.062, 0.0, 0.1))
        .with_param(float_param("diffusion_a", 1.0, 0.0, 1.2))
        .with_param(float_param("diffusion_b", 0.5, 0.0, 1.2))
        // Multiplier of the 600 simulation steps per second.
        .with_param(float_param("speed", 1.0, 0.0, 4.0))
        // Simulation grid as a fraction of the output resolution.
        .with_param(float_param("scale", 0.5, 0.05, 1.0))
        // Wrapping, closed.
        .with_param(ParamDef::new("edges", ParamValue::Int(0)).choices(2))
        // Random start.
        .with_param(ParamDef::new("random_seed", ParamValue::Int(1)).range(0.0, 100_000.0))
        // While true, the simulation is held at its starting state.
        .with_param(ParamDef::new("reset", ParamValue::Bool(false)))
        // Change of feed and kill at the extreme values of the modulation input.
        .with_param(float_param("feed_modulation", 0.015, 0.0, 0.05))
        .with_param(float_param("kill_modulation", 0.005, 0.0, 0.02))
        // Two colors, raw (A in red, B in green).
        .with_param(ParamDef::new("output_mode", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("color_a", ParamValue::Color([0.004, 0.01, 0.03, 1.0])))
        .with_param(ParamDef::new("color_b", ParamValue::Color([0.9, 0.62, 0.35, 1.0])))
}

define_node!(definition);
