//! `audio.analyse` : canaux d'une entrée audio (voir `projekt_audio`). Canaux : `basses`,
//! `mediums`, `aigus`, `niveau`, `attaque_basses`, `attaque_mediums`, `attaque_aigus`.
//!
//! L'entrée n'est ouverte qu'à la première évaluation d'un nœud de ce type : sans nœud, aucun
//! micro n'est ouvert. Elle est partagée entre les nœuds qui demandent le même périphérique.
//! Sans périphérique utilisable (absent, refusé, introuvable), le nœud rend des zéros.
//! `gain` et `lissage` s'appliquent aux bandes et au niveau ; les attaques sont rendues telles
//! quelles (elles décroissent déjà d'elles-mêmes).

use std::sync::Arc;

use projekt_audio::{EntreeAudio, NOMS_CANAUX};

use crate::{Contexte, Operateur, Params, Resultat, operateur};

/// Canaux continus (bandes et niveau), lissés ; les trois suivants sont les attaques.
const CONTINUS: usize = 4;

#[derive(Default)]
struct AnalyseAudio {
    /// Périphérique demandé et son entrée partagée.
    entree: Option<(String, Arc<EntreeAudio>)>,
    /// Valeurs lissées des canaux continus.
    lisse: [f32; CONTINUS],
}

impl Operateur for AnalyseAudio {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let peripherique = ctx.params.texte("device");
        let gain = ctx.params.float("gain").max(0.0);
        let lissage = ctx.params.float("lissage").clamp(0.0, 0.99);

        if self.entree.as_ref().is_none_or(|(p, _)| *p != peripherique) {
            let entree = projekt_audio::partage(&peripherique);
            self.entree = Some((peripherique, entree));
        }
        let instantane = self
            .entree
            .as_ref()
            .map(|(_, e)| e.instantane())
            .unwrap_or_default();
        let valeurs = instantane.valeurs();

        let mut canaux = Vec::with_capacity(valeurs.len());
        for (i, (nom, v)) in NOMS_CANAUX.iter().zip(valeurs).enumerate() {
            let rendu = if i < CONTINUS {
                let cible = (v * gain).clamp(0.0, 1.0);
                self.lisse[i] = lissage * self.lisse[i] + (1.0 - lissage) * cible;
                self.lisse[i]
            } else {
                v
            };
            canaux.push((nom.to_string(), rendu));
        }
        Ok(Resultat::Canaux(canaux))
    }
}

operateur!("audio.analyse", AnalyseAudio);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn canal(e: &crate::Engine, n: NodeId, nom: &str) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == nom).unwrap().1
    }

    #[test]
    fn sans_peripherique_rend_zeros() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "audio.analyse");
        param(
            &mut g,
            n,
            "device",
            ParamValue::Texte("projekt-test-peripherique-absent".into()),
        );
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        for nom in projekt_audio::NOMS_CANAUX {
            assert_eq!(canal(&e, n, nom), 0.0, "canal {nom}");
        }
        assert_eq!(e.canaux(n).len(), projekt_audio::NOMS_CANAUX.len());
    }
}
