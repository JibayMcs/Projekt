//! Synchronized subtitles: reads an .srt or .lrc file and draws the current phrase with the style
//! of `texture.text`; the `events` output publishes channels (line, trigger, progress...) that
//! can drive other nodes (an explosion on each phrase, for example).
//!
//! One node has both outputs (`output`: Texture, `events`: Channels), like the hand sources:
//! the parser, the clock and the text rendering are shared, with nothing to wire between two
//! nodes.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.subtitles", "texture")
        .with_optional_input("input", PortType::Channels)
        .with_output("output", PortType::Texture)
        .with_output("events", PortType::Channels)
        .with_channel("line")
        .with_channel("trigger")
        .with_channel("progress")
        .with_channel("age")
        .with_channel("active")
        .with_channel("count")
        .with_channel("time")
        .with_channel("duration")
        .with_param(ParamDef::new("file", ParamValue::Text(String::new())).file(&["srt", "lrc"]))
        .with_param(ParamDef::new("source", ParamValue::Int(0)).choices(3))
        .with_param(ParamDef::new("unit", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("channel", ParamValue::Text("position".into())))
        .with_param(ParamDef::new("tempo", ParamValue::Float(120.0)).range(1.0, 400.0).unit("BPM"))
        .with_param(ParamDef::new("offset", ParamValue::Float(0.0)).range(-100000.0, 100000.0).unit("s"))
        .with_param(ParamDef::new("max_duration", ParamValue::Float(5.0)).range(0.1, 600.0).unit("s"))
        .with_param(ParamDef::new("pulse", ParamValue::Float(0.1)).range(0.001, 10.0).unit("s"))
        .with_param(ParamDef::new("transform_case", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("fade", ParamValue::Float(0.0)).range(0.0, 10.0).unit("s"))
        .with_param(ParamDef::new("font", ParamValue::Text(String::new())).file(&["ttf", "otf"]))
        .with_param(ParamDef::new("size", ParamValue::Float(0.08)).range(0.005, 2.0))
        .with_param(ParamDef::new("line_spacing", ParamValue::Float(1.0)).range(0.3, 4.0))
        .with_param(ParamDef::new("align", ParamValue::Int(1)).choices(3))
        .with_param(ParamDef::new("position", ParamValue::Vec2([0.5, 0.85])).range(-1.0, 2.0))
        .with_param(ParamDef::new("color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(ParamDef::new("outline_width", ParamValue::Float(0.004)).range(0.0, 0.1))
        .with_param(ParamDef::new("outline_color", ParamValue::Color([0.0, 0.0, 0.0, 1.0])))
        .with_param(ParamDef::new("shadow_offset", ParamValue::Vec2([0.01, 0.01])).range(-0.5, 0.5))
        .with_param(ParamDef::new("shadow_color", ParamValue::Color([0.0, 0.0, 0.0, 0.0])))
        .with_param(ParamDef::new("antialiasing", ParamValue::Bool(true)))
}

define_node!(definition);
