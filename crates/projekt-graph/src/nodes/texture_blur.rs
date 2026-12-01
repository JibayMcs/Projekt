//! Separable gaussian blur (two passes), or directional (one pass).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.blur", "Flou", "Texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("radius", "Rayon", ParamValue::Float(8.0)).range(0.0, 256.0).unit("px"))
        .with_param(
            ParamDef::new("quality", "Qualité", ParamValue::Int(1)).choices(&["Basse", "Moyenne", "Haute", "Très haute"]),
        )
        .with_param(ParamDef::new("directional", "Directionnel", ParamValue::Bool(false)))
        .with_param(ParamDef::new("angle", "Angle", ParamValue::Float(0.0)).range(-360.0, 360.0).unit("°"))
}

define_node!(definition);
