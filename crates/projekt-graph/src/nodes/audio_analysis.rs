//! Audio analysis: bass, mids, treble, level and attack channels of an audio input.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("audio.analysis", "Analyse audio", "Canaux").with_channel("bass").with_channel("mids").with_channel("treble").with_channel("level").with_channel("bass_attack").with_channel("mids_attack").with_channel("treble_attack")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new(
            "device",
            "Périphérique (sortie système = son joué par la machine ; vide = entrée par défaut)",
            // Same name as `projekt_audio::SYSTEM_OUTPUT` (this crate does not depend on projekt-audio).
            ParamValue::Text("sortie système".into()),
        ))
        .with_param(ParamDef::new("gain", "Gain", ParamValue::Float(1.0)).range(0.0, 8.0))
        .with_param(
            ParamDef::new("smoothing", "Lissage", ParamValue::Float(0.0)).range(0.0, 0.99),
        )
        // Source: 0 = device (default, existing projects), 1 = file.
        .with_param(
            ParamDef::new("source", "Source", ParamValue::Int(0)).choices(&["Périphérique", "Fichier"]),
        )
        .with_param(ParamDef::new(
            "file",
            "Fichier audio (source Fichier ; chemin relatif au projet)",
            ParamValue::Text(String::new()),
        ))
        .with_param(ParamDef::new("playing", "Lecture (source Fichier)", ParamValue::Bool(true)))
        .with_param(ParamDef::new("loop", "Boucle (source Fichier)", ParamValue::Bool(true)))
        .with_param(ParamDef::new(
            "muted",
            "Muet (source Fichier : analyse seule, sans son)",
            ParamValue::Bool(false),
        ))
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
            ["device", "gain", "smoothing", "source", "file", "playing", "loop", "muted"]
        );
        assert_eq!(
            def.param("device").map(|p| p.type_),
            Some(ParamKind::Text)
        );
        // Old project: the default source stays the device.
        assert_eq!(def.param("source").map(|p| p.default.clone()), Some(ParamValue::Int(0)));
    }
}
