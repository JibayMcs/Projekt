//! Script: output channels computed by a Rhai script from up to two inputs, the time, the
//! Ableton transport and a state kept between frames.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

const DEFAULT_CODE: &str = "// Inputs: a, b (maps), time, dt, tempo, beats, state (kept between frames).
// The script returns the output channels as a map.
#{ value: 0.5 + 0.5 * sin(time * 2.0) }
";

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.script", "channels").stateful()
        .with_optional_input("a", PortType::Channels)
        .with_optional_input("b", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("code", ParamValue::Text(DEFAULT_CODE.into())))
        .with_param(ParamDef::new("reset_button", ParamValue::Bool(false)))
}

define_node!(definition);
