//! 2D incompressible fluid on the GPU: colored ink carried by a velocity field.
//!
//! Every input is optional. Without `emission`, three colored jets circle the center so that the
//! node always shows something. `velocity` takes a vector field (the `flow` output of
//! `texture.optical_flow`, with `rate` set to "per frame at 60 fps"), `obstacles` a mask.
//! Outputs: `output` (color) and `velocity` (vector field at the simulation resolution, encoding
//! chosen for `texture.displace`, `texture.datamosh` or `texture.particles`).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn float_param(id: &str, default: f32, min: f32, max: f32) -> ParamDef {
    ParamDef::new(id, ParamValue::Float(default)).range(min, max)
}

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.fluid", "texture").stateful()
        .with_optional_input("emission", PortType::Texture)
        .with_optional_input("velocity", PortType::Texture)
        .with_optional_input("obstacles", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_output("velocity", PortType::Texture)
        // Simulation grid as a fraction of the output resolution.
        .with_param(float_param("scale", 0.5, 0.05, 1.0))
        // Jacobi iterations of the pressure solve, per simulation step.
        .with_param(ParamDef::new("iterations", ParamValue::Int(30)).range(1.0, 80.0))
        .with_param(float_param("viscosity", 0.05, 0.0, 1.0))
        .with_param(float_param("vorticity", 20.0, 0.0, 100.0))
        // Exponential decay rates, per second.
        .with_param(float_param("velocity_dissipation", 0.3, 0.0, 10.0))
        .with_param(float_param("color_dissipation", 0.5, 0.0, 10.0))
        // Rate at which the emission replaces the ink, per second at full luminance.
        .with_param(float_param("injection", 6.0, 0.0, 30.0))
        // Strength of the velocity input (and of the default jets).
        .with_param(float_param("force", 1.0, 0.0, 10.0))
        .with_param(float_param("buoyancy", 0.3, -5.0, 5.0))
        .with_param(float_param("gravity", 0.0, -5.0, 5.0))
        // Closed, open, wrapping.
        .with_param(ParamDef::new("edges", ParamValue::Int(0)).choices(3))
        // Encodings: RG map of Displace, motion input of Datamosh, uv per frame at 60 fps,
        // uv per second (field of Particles).
        .with_param(ParamDef::new("velocity_encoding", ParamValue::Int(0)).choices(4))
        .with_param(ParamDef::new("output_encoding", ParamValue::Int(0)).choices(4))
        .with_param(float_param("velocity_scale", 1.0, 0.0, 100.0))
        // While true, the simulation is held empty.
        .with_param(ParamDef::new("reset", ParamValue::Bool(false)))
}

define_node!(definition);
