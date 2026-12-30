//! Merged image, layer or group of a Photoshop file (docs/dev/td/psd.md).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.image_layers", "texture")
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("file", ParamValue::Text(String::new())).file(&["psd"]))
        // Empty: the merged image. Otherwise `Group/Layer`, or a name alone.
        .with_param(ParamDef::new("layer", ParamValue::Text(String::new())))
        // Off: the layer keeps its position in the document. On: cropped to its content.
        .with_param(ParamDef::new("crop", ParamValue::Bool(false)))
        .with_param(ParamDef::new("fit", ParamValue::Int(0)).choices(3))
}

define_node!(definition);
