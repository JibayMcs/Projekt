//! Chromatic shift: radial aberration (from the center) or directional (along an angle).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.chromatic_shift", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("intensity", ParamValue::Float(0.01)).range(0.0, 0.2))
        .with_param(
            ParamDef::new("mode", ParamValue::Int(0)).choices(2),
        )
        .with_param(
            ParamDef::new("angle", ParamValue::Float(0.0)).range(-180.0, 180.0).unit("°"),
        )
}

define_node!(definition);
