//! Audio player: plays an mp3, wav, flac or ogg file and publishes transport and analysis.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("audio.player", "channels").with_channel("playing").with_channel("bpm").with_channel("beats").with_channel("beat").with_channel("bar").with_channel("pulse").with_channel("position").with_channel("duration").with_channel("bass").with_channel("mids").with_channel("treble").with_channel("level").with_channel("bass_attack").with_channel("mids_attack").with_channel("treble_attack")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("file", ParamValue::Text(String::new())).file(&["mp3", "wav", "flac", "ogg", "m4a", "aac"]))
        .with_param(ParamDef::new("playing", ParamValue::Bool(true)))
        .with_param(ParamDef::new("loop", ParamValue::Bool(true)))
        .with_param(ParamDef::new("speed", ParamValue::Float(1.0)).range(0.0, 4.0))
        .with_param(ParamDef::new("tempo", ParamValue::Float(120.0)).range(20.0, 400.0).unit("bpm"))
        .with_param(
            ParamDef::new("offset", ParamValue::Float(0.0)).range(-60.0, 600.0).unit("s"),
        )
        .with_param(ParamDef::new("signature", ParamValue::Int(4)).range(1.0, 16.0))
        .with_param(
            ParamDef::new("start", ParamValue::Float(0.0))
                .range(0.0, 36000.0)
                .unit("s"),
        )
        .with_param(ParamDef::new("volume", ParamValue::Float(1.0)).range(0.0, 2.0))
        .with_param(ParamDef::new("muted", ParamValue::Bool(false)))
        .with_param(
            ParamDef::new("device", ParamValue::Text(String::new())),
        )
        .with_param(ParamDef::new("release", ParamValue::Float(0.25)).range(0.0, 10.0).unit("s"))
}

define_node!(definition);

#[cfg(test)]
mod tests {
    use crate::registry;

    #[test]
    fn audio_player_in_registry() {
        let def = registry().get("audio.player").expect("nœud audio.player dans le registre");
        assert_eq!(def.outputs.len(), 1);
        assert!(def.param("file").is_some() && def.param("tempo").is_some());
    }
}
