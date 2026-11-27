//! Analyse audio : canaux basses, médiums, aigus, niveau et attaques d'une entrée audio.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("audio.analyse", "Analyse audio", "Canaux")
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
}

definir_noeud!(definition);

#[cfg(test)]
mod tests {
    use crate::{ParamKind, registry};

    #[test]
    fn analyse_audio_dans_le_registre_avec_ses_parametres() {
        let def = registry()
            .get("audio.analyse")
            .expect("nœud audio.analyse dans le registre");
        assert_eq!(def.sorties.len(), 1);
        let noms: Vec<&str> = def.parametres.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(noms, ["device", "gain", "lissage"]);
        assert_eq!(
            def.parametre("device").map(|p| p.type_),
            Some(ParamKind::Texte)
        );
    }
}
