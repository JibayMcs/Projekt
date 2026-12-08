//! Image PNG, JPEG ou WebP lue depuis un fichier.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.image", "texture")
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("file", ParamValue::Text(String::new())).file(&["png", "jpg", "jpeg", "webp"]))
        .with_param(
            ParamDef::new("fit", ParamValue::Int(0)).choices(3),
        )
}

define_node!(definition);
