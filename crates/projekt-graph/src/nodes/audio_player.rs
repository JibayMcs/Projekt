//! Audio player: plays an mp3, wav, flac or ogg file and publishes transport and analysis.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("audio.player", "Lecteur audio", "Canaux").with_channel("playing").with_channel("bpm").with_channel("beats").with_channel("beat").with_channel("bar").with_channel("pulse").with_channel("position").with_channel("duration").with_channel("bass").with_channel("mids").with_channel("treble").with_channel("level").with_channel("bass_attack").with_channel("mids_attack").with_channel("treble_attack")
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("file", "Fichier audio (chemin relatif au projet)", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("playing", "Lecture", ParamValue::Bool(true)))
        .with_param(ParamDef::new("loop", "Boucle", ParamValue::Bool(true)))
        .with_param(ParamDef::new("speed", "Vitesse", ParamValue::Float(1.0)).range(0.0, 4.0))
        .with_param(ParamDef::new("tempo", "Tempo du fichier", ParamValue::Float(120.0)).range(20.0, 400.0).unit("bpm"))
        .with_param(
            ParamDef::new("offset", "Décalage du premier temps", ParamValue::Float(0.0)).range(-60.0, 600.0).unit("s"),
        )
        .with_param(ParamDef::new("signature", "Temps par mesure", ParamValue::Int(4)).range(1.0, 16.0))
        .with_param(
            ParamDef::new("start", "Position de départ (aller à : changer la valeur)", ParamValue::Float(0.0))
                .range(0.0, 36000.0)
                .unit("s"),
        )
        .with_param(ParamDef::new("volume", "Volume", ParamValue::Float(1.0)).range(0.0, 2.0))
        .with_param(ParamDef::new("muted", "Muet", ParamValue::Bool(false)))
        .with_param(
            ParamDef::new("device", "Sortie audio (vide = sortie par défaut)", ParamValue::Text(String::new())),
        )
        .with_param(ParamDef::new("release", "Relâche du pulse", ParamValue::Float(0.25)).range(0.0, 10.0).unit("s"))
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
