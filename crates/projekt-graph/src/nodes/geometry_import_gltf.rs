//! glTF import: meshes (with their textures) of a `.gltf` or `.glb` file.

use super::geometry_common::{with_preview, float_param, new_node};
use crate::{NodeKindDef, ParamDef, ParamValue, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.import_gltf")
            .with_param(ParamDef::new(
                "file",
                ParamValue::Text(String::new()),
            ).file(&["gltf", "glb"]))
            .with_param(float_param("scale", 1.0, 0.0001, 10000.0))
            // Name filters (comma-separated, `*` wildcard); empty: the whole scene.
            .with_param(ParamDef::new("mesh_filter", ParamValue::Text(String::new())))
            .with_param(ParamDef::new("material_filter", ParamValue::Text(String::new()))),
    )
}

define_node!(definition);
