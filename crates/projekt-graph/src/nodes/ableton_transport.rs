//! Ableton transport: playback, tempo, position and phases of Live's transport (Projekt Link).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("ableton.transport", "Ableton transport", "Ableton").with_channel("playing").with_channel("bpm").with_channel("beats").with_channel("beat").with_channel("bar").with_channel("pulse")
        .with_output("output", PortType::Channels)
        .with_param(
            ParamDef::new("release", "Relâche du pulse", ParamValue::Float(0.25)).range(0.0, 10.0).unit("s"),
        )
}

define_node!(definition);
