//! Lecteur audio : joue un fichier mp3, wav, flac ou ogg et publie transport et analyse.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("audio.lecteur", "Lecteur audio", "Canaux").avec_canal("playing").avec_canal("bpm").avec_canal("beats").avec_canal("beat").avec_canal("bar").avec_canal("pulse").avec_canal("position").avec_canal("duree").avec_canal("basses").avec_canal("mediums").avec_canal("aigus").avec_canal("niveau").avec_canal("attaque_basses").avec_canal("attaque_mediums").avec_canal("attaque_aigus")
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(ParamDef::new("fichier", "Fichier audio (chemin relatif au projet)", ParamValue::Texte(String::new())))
        .avec_parametre(ParamDef::new("lecture", "Lecture", ParamValue::Bool(true)))
        .avec_parametre(ParamDef::new("boucle", "Boucle", ParamValue::Bool(true)))
        .avec_parametre(ParamDef::new("vitesse", "Vitesse", ParamValue::Float(1.0)).plage(0.0, 4.0))
        .avec_parametre(ParamDef::new("tempo", "Tempo du fichier", ParamValue::Float(120.0)).plage(20.0, 400.0).unite("bpm"))
        .avec_parametre(
            ParamDef::new("decalage", "Décalage du premier temps", ParamValue::Float(0.0)).plage(-60.0, 600.0).unite("s"),
        )
        .avec_parametre(ParamDef::new("signature", "Temps par mesure", ParamValue::Int(4)).plage(1.0, 16.0))
        .avec_parametre(
            ParamDef::new("depart", "Position de départ (aller à : changer la valeur)", ParamValue::Float(0.0))
                .plage(0.0, 36000.0)
                .unite("s"),
        )
        .avec_parametre(ParamDef::new("volume", "Volume", ParamValue::Float(1.0)).plage(0.0, 2.0))
        .avec_parametre(ParamDef::new("muet", "Muet", ParamValue::Bool(false)))
        .avec_parametre(
            ParamDef::new("device", "Sortie audio (vide = sortie par défaut)", ParamValue::Texte(String::new())),
        )
        .avec_parametre(ParamDef::new("relache", "Relâche du pulse", ParamValue::Float(0.25)).plage(0.0, 10.0).unite("s"))
}

definir_noeud!(definition);

#[cfg(test)]
mod tests {
    use crate::registry;

    #[test]
    fn lecteur_audio_dans_le_registre() {
        let def = registry().get("audio.lecteur").expect("nœud audio.lecteur dans le registre");
        assert_eq!(def.sorties.len(), 1);
        assert!(def.parametre("fichier").is_some() && def.parametre("tempo").is_some());
    }
}
