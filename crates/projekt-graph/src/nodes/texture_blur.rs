//! Separable gaussian blur (two passes), or directional (one pass).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.blur", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("radius", ParamValue::Float(8.0)).range(0.0, 256.0).unit("px"))
        .with_param(
            ParamDef::new("quality", ParamValue::Int(1)).choices(4),
        )
        .with_param(ParamDef::new("directional", ParamValue::Bool(false)))
        .with_param(ParamDef::new("angle", ParamValue::Float(0.0)).range(-360.0, 360.0).unit("°"))
}

define_node!(definition);
