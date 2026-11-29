//! Analyse audio : canaux basses, médiums, aigus, niveau et attaques d'une entrée audio.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("audio.analyse", "Analyse audio", "Canaux").avec_canal("basses").avec_canal("mediums").avec_canal("aigus").avec_canal("niveau").avec_canal("attaque_basses").avec_canal("attaque_mediums").avec_canal("attaque_aigus")
        .avec_sortie("sortie", PortType::Canaux)
        .avec_parametre(ParamDef::new(
            "device",
            "Périphérique (sortie système = son joué par la machine ; vide = entrée par défaut)",
            // Même nom que `projekt_audio::SORTIE_SYSTEME` (ce crate ne dépend pas de projekt-audio).
            ParamValue::Texte("sortie système".into()),
        ))
        .avec_parametre(ParamDef::new("gain", "Gain", ParamValue::Float(1.0)).plage(0.0, 8.0))
        .avec_parametre(
            ParamDef::new("lissage", "Lissage", ParamValue::Float(0.0)).plage(0.0, 0.99),
        )
        // Source : 0 = périphérique (défaut, projets existants), 1 = fichier.
        .avec_parametre(
            ParamDef::new("source", "Source", ParamValue::Int(0)).choix(&["Périphérique", "Fichier"]),
        )
        .avec_parametre(ParamDef::new(
            "fichier",
            "Fichier audio (source Fichier ; chemin relatif au projet)",
            ParamValue::Texte(String::new()),
        ))
        .avec_parametre(ParamDef::new("lecture", "Lecture (source Fichier)", ParamValue::Bool(true)))
        .avec_parametre(ParamDef::new("boucle", "Boucle (source Fichier)", ParamValue::Bool(true)))
        .avec_parametre(ParamDef::new(
            "muet",
            "Muet (source Fichier : analyse seule, sans son)",
            ParamValue::Bool(false),
        ))
}

definir_noeud!(definition);

#[cfg(test)]
mod tests {
    use crate::{ParamKind, ParamValue, registry};

    #[test]
    fn analyse_audio_dans_le_registre_avec_ses_parametres() {
        let def = registry()
            .get("audio.analyse")
            .expect("nœud audio.analyse dans le registre");
        assert_eq!(def.sorties.len(), 1);
        let noms: Vec<&str> = def.parametres.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            noms,
            ["device", "gain", "lissage", "source", "fichier", "lecture", "boucle", "muet"]
        );
        assert_eq!(
            def.parametre("device").map(|p| p.type_),
            Some(ParamKind::Texte)
        );
        // Projet ancien : la source par défaut reste le périphérique.
        assert_eq!(def.parametre("source").map(|p| p.defaut.clone()), Some(ParamValue::Int(0)));
    }
}
