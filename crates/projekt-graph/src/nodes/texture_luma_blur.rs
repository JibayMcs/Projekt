//! Luma blur: a blur whose radius changes per pixel with the luminance of a map (depth of
//! field): a bright map pixel blurs its image pixel up to `max_radius`, a dark one keeps it sharp.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.luma_blur", "texture")
        .with_input("input", PortType::Texture)
        .with_input("map", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("max_radius", ParamValue::Float(20.0)).range(0.0, 200.0).unit("px"))
}

define_node!(definition);
