//! glTF import: meshes (and base color texture) of a `.gltf` or `.glb` file.

use super::geometry_common::{with_preview, float_param, new_node};
use crate::{NodeKindDef, ParamDef, ParamValue, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.import_gltf", "Import glTF")
            .with_param(ParamDef::new(
                "file",
                "Fichier (.gltf ou .glb ; chemin relatif au projet)",
                ParamValue::Text(String::new()),
            ))
            .with_param(float_param("scale", "Échelle", 1.0, 0.0001, 10000.0)),
    )
}

define_node!(definition);
