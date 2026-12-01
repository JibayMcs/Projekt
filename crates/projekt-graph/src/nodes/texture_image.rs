//! Image PNG, JPEG ou WebP lue depuis un fichier.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.image", "Image", "Texture")
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("file", "Fichier (PNG, JPEG, WebP ; chemin relatif au projet)", ParamValue::Text(String::new())))
        .with_param(
            ParamDef::new("fit", "Ajustement", ParamValue::Int(0)).choices(&["Remplir", "Tout montrer", "Étirer"]),
        )
}

define_node!(definition);
