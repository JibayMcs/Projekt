//! Text rendered with a font: multiline, aligned, with outline and shadow.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.text", "texture")
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("text", ParamValue::Text("Projekt".into())))
        .with_param(ParamDef::new("font", ParamValue::Text(String::new())).file(&["ttf", "otf"]))
        .with_param(ParamDef::new("size", ParamValue::Float(0.15)).range(0.005, 2.0))
        .with_param(ParamDef::new("line_spacing", ParamValue::Float(1.0)).range(0.3, 4.0))
        .with_param(ParamDef::new("align", ParamValue::Int(1)).choices(3))
        .with_param(ParamDef::new("position", ParamValue::Vec2([0.5, 0.5])).range(-1.0, 2.0))
        .with_param(ParamDef::new("color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(ParamDef::new("outline_width", ParamValue::Float(0.0)).range(0.0, 0.1))
        .with_param(ParamDef::new("outline_color", ParamValue::Color([0.0, 0.0, 0.0, 1.0])))
        .with_param(ParamDef::new("shadow_offset", ParamValue::Vec2([0.01, 0.01])).range(-0.5, 0.5))
        .with_param(ParamDef::new("shadow_color", ParamValue::Color([0.0, 0.0, 0.0, 0.0])))
        .with_param(ParamDef::new("antialiasing", ParamValue::Bool(true)))
}

define_node!(definition);
