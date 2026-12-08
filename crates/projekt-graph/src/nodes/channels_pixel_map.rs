//! Pixel mapping: the color of an image at N points, as channels (`r1`, `g1`, `b1`...).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.pixel_map", "channels")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Channels)
        // 0: line, 1: grid, 2: list of positions.
        .with_param(ParamDef::new("layout", ParamValue::Int(0)).choices(3))
        // Line.
        .with_param(ParamDef::new("count", ParamValue::Int(16)).range(1.0, 2048.0))
        .with_param(ParamDef::new("start", ParamValue::Vec2([0.0, 0.5])).range(0.0, 1.0))
        .with_param(ParamDef::new("end", ParamValue::Vec2([1.0, 0.5])).range(0.0, 1.0))
        // Grid.
        .with_param(ParamDef::new("columns", ParamValue::Int(8)).range(1.0, 256.0))
        .with_param(ParamDef::new("rows", ParamValue::Int(8)).range(1.0, 256.0))
        .with_param(ParamDef::new("serpentine", ParamValue::Bool(false)))
        .with_param(ParamDef::new("x", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("y", ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("width", ParamValue::Float(1.0)).range(0.0, 1.0))
        .with_param(ParamDef::new("height", ParamValue::Float(1.0)).range(0.0, 1.0))
        // List: `x,y; x,y`, coordinates from 0 to 1.
        .with_param(ParamDef::new("positions", ParamValue::Text("0.25,0.5; 0.75,0.5".into())))
}

define_node!(definition);
