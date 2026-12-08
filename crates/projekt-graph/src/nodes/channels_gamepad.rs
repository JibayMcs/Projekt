//! Game controller input: sticks, triggers and buttons as channels.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.gamepad", "channels")
        .with_output("output", PortType::Channels)
        // Part of the name of the controller; empty: any.
        .with_param(ParamDef::new("device", ParamValue::Text(String::new())))
        // Which one among the matching controllers (two identical ones, for example).
        .with_param(ParamDef::new("number", ParamValue::Int(1)).range(1.0, 8.0))
        // Share of the stick travel around the center read as 0.
        .with_param(ParamDef::new("deadzone", ParamValue::Float(0.1)).range(0.0, 0.9))
}

define_node!(definition);
