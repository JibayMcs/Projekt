//! Mapping surfaces: every surface of an output (quads, triangles, ellipses, polygons, grids) in a
//! single node, each with its source, its opacity and its blend mode (see [`crate::surfaces`]).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node, surfaces::SOURCES};

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("texture.surfaces", "texture");
    for i in 1..=SOURCES {
        def = def.with_optional_input(&format!("input_{i}"), PortType::Texture);
    }
    def.with_optional_input("channels", PortType::Channels)
        .with_output("output", PortType::Texture)
        // List of surfaces (JSON, see `crate::surfaces`).
        .with_param(ParamDef::new("surfaces", ParamValue::Text(String::new())).hidden())
        .with_param(ParamDef::new("channel_mode", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("quality", ParamValue::Int(2)).choices(3))
}

define_node!(definition);
