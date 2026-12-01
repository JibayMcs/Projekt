//! Tile: the input repeated in a grid of columns x rows tiles, with a shift per row, an
//! alternating mirror and a rotation of each tile.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.tile", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("columns", ParamValue::Int(2)).range(1.0, 16.0))
        .with_param(ParamDef::new("rows", ParamValue::Int(2)).range(1.0, 16.0))
        .with_param(ParamDef::new("row_offset", ParamValue::Float(0.0)).range(-1.0, 1.0))
        .with_param(ParamDef::new("rotation", ParamValue::Float(0.0)).range(-360.0, 360.0).unit("°"))
        .with_param(ParamDef::new("mirror", ParamValue::Int(0)).choices(2))
}

define_node!(definition);
