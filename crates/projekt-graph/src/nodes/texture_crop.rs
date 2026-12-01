//! Crop of a texture, as a proportion removed from each edge. The output resolution
//! (Inherited mode) is that of the cropped input.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.crop", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("left", ParamValue::Float(0.0)).range(0.0, 0.99))
        .with_param(ParamDef::new("right", ParamValue::Float(0.0)).range(0.0, 0.99))
        .with_param(ParamDef::new("top", ParamValue::Float(0.0)).range(0.0, 0.99))
        .with_param(ParamDef::new("bottom", ParamValue::Float(0.0)).range(0.0, 0.99))
        .with_framing("left", "right", "top", "bottom")
}

define_node!(definition);
