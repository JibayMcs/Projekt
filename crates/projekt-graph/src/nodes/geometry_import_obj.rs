//! Wavefront OBJ import (as written by Meshroom): mesh, materials and textures of a `.obj` file.

use super::geometry_common::{float_param, new_node, with_preview};
use crate::{NodeKindDef, ParamDef, ParamValue, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.import_obj")
            .with_param(ParamDef::new("file", ParamValue::Text(String::new())).file(&["obj"]))
            .with_param(ParamDef::new("center", ParamValue::Bool(true)))
            .with_param(ParamDef::new("normalize", ParamValue::Bool(true)))
            .with_param(float_param("size", 2.0, 0.001, 1000.0))
            .with_param(ParamDef::new("up_axis", ParamValue::Int(0)).choices(2))
            .with_param(ParamDef::new("flip_v", ParamValue::Bool(true))),
    )
}

define_node!(definition);
