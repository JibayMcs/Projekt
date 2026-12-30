//! Audio analysis: bass, mids, treble, level and attack channels of an audio input.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("audio.analysis", "channels").stateful_when_positive("smoothing").with_channel("bass").with_channel("mids").with_channel("treble").with_channel("level").with_channel("bass_attack").with_channel("mids_attack").with_channel("treble_attack")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new(
            "device",
            // Same name as `projekt_audio::SYSTEM_OUTPUT` (this crate does not depend on projekt-audio).
            ParamValue::Text("system output".into()),
        ))
        .with_param(ParamDef::new("gain", ParamValue::Float(1.0)).range(0.0, 8.0))
        .with_param(
            ParamDef::new("smoothing", ParamValue::Float(0.0)).range(0.0, 0.99),
        )
        // Source: 0 = device (default, existing projects), 1 = file, 2 = Ableton (the analysis
        // sent by Projekt Link FX on the `slot` below).
        .with_param(
            ParamDef::new("source", ParamValue::Int(0)).choices(3),
        )
        .with_param(ParamDef::new(
            "file",
            ParamValue::Text(String::new()),
        ).file(&["mp3", "wav", "flac", "ogg", "m4a", "aac"]))
        .with_param(ParamDef::new("playing", ParamValue::Bool(true)))
        .with_param(ParamDef::new("loop", ParamValue::Bool(true)))
        .with_param(ParamDef::new(
            "muted",
            ParamValue::Bool(false),
        ))
        // Slot of the Projekt Link FX plugin (Ableton source), as for the `ableton.*` nodes.
        .with_param(ParamDef::new("slot", ParamValue::Int(1)).range(1.0, 16.0))
}

define_node!(definition);

#[cfg(test)]
mod tests {
    use crate::{ParamKind, ParamValue, registry};

    #[test]
    fn audio_analysis_in_registry_with_its_params() {
        let def = registry()
            .get("audio.analysis")
            .expect("nœud audio.analysis dans le registre");
        assert_eq!(def.outputs.len(), 1);
        let names: Vec<&str> = def.params.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            names,
            ["device", "gain", "smoothing", "source", "file", "playing", "loop", "muted", "slot"]
        );
        assert_eq!(
            def.param("device").map(|p| p.type_),
            Some(ParamKind::Text)
        );
        // Old project: the default source stays the device.
        assert_eq!(def.param("source").map(|p| p.default.clone()), Some(ParamValue::Int(0)));
        assert_eq!(def.param("slot").map(|p| p.default.clone()), Some(ParamValue::Int(1)));
    }
}
