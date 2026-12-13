//! Grid warp: deforms a texture with a grid of control points (video mapping).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node, regular_grid};

/// Smallest and largest number of control points per axis.
const GRID_MIN: i32 = 2;
const GRID_MAX: i32 = 17;

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.grid_warp", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("cols", ParamValue::Int(3)).range(GRID_MIN as f32, GRID_MAX as f32))
        .with_param(ParamDef::new("rows", ParamValue::Int(3)).range(GRID_MIN as f32, GRID_MAX as f32))
        .with_param(
            ParamDef::new("points", ParamValue::Points(regular_grid(3, 3)))
                .range(-2.0, 3.0)
                .max_points((GRID_MAX * GRID_MAX) as usize),
        )
        .with_param(ParamDef::new("interpolation", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("subdivision", ParamValue::Int(16)).range(4.0, 64.0))
        .with_param(ParamDef::new("mask", ParamValue::Bool(true)))
        .with_param(ParamDef::new("show_grid", ParamValue::Bool(false)))
}

define_node!(definition);
