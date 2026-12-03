//! CRT screen: emulation of a cathode ray tube TV or monitor (curved glass, scanlines,
//! phosphor mask, halation and analog signal defects).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn float(id: &str, default: f32, min: f32, max: f32) -> ParamDef {
    ParamDef::new(id, ParamValue::Float(default)).range(min, max)
}

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.crt", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        // Consumer TV, PVM monitor, arcade cabinet, green monochrome, amber monochrome.
        .with_param(ParamDef::new("style", ParamValue::Int(0)).choices(5))
        .with_param(float("curvature", 0.25, 0.0, 1.0))
        .with_param(float("corner_radius", 0.06, 0.0, 0.5))
        .with_param(float("scanlines", 0.4, 0.0, 1.0))
        .with_param(float("lines", 240.0, 60.0, 2160.0))
        .with_param(ParamDef::new("follow_resolution", ParamValue::Bool(false)))
        // From the style, none, aperture grille, shadow mask, slot mask.
        .with_param(ParamDef::new("mask", ParamValue::Int(0)).choices(5))
        .with_param(float("mask_strength", 0.35, 0.0, 1.0))
        .with_param(float("mask_size", 3.0, 3.0, 24.0).unit("px"))
        .with_param(float("glow", 0.25, 0.0, 1.0))
        .with_param(float("softness", 1.0, 0.0, 8.0).unit("px"))
        .with_param(float("convergence", 1.0, -10.0, 10.0).unit("px"))
        .with_param(float("vignette", 0.35, 0.0, 1.0))
        .with_param(float("noise", 0.05, 0.0, 1.0))
        .with_param(float("flicker", 0.1, 0.0, 1.0))
        .with_param(float("hum_strength", 0.12, 0.0, 1.0))
        .with_param(float("hum_speed", 0.15, -2.0, 2.0))
        .with_param(ParamDef::new("interlace", ParamValue::Bool(false)))
        .with_param(float("brightness", 1.35, 0.0, 3.0))
        .with_param(float("contrast", 1.05, 0.0, 2.0))
}

define_node!(definition);
