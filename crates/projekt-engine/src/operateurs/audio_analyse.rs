//! `audio.analyse` : canaux d'une entrée audio (voir `projekt_audio`). Canaux : `basses`,
//! `mediums`, `aigus`, `niveau`, `attaque_basses`, `attaque_mediums`, `attaque_aigus`.
//!
//! L'entrée n'est ouverte qu'à la première évaluation d'un nœud de ce type : sans nœud, aucun
//! micro n'est ouvert. Elle est partagée entre les nœuds qui demandent le même périphérique.
//! Sans périphérique utilisable (absent, refusé, introuvable), le nœud signale l'erreur sur
//! son panneau et réessaie d'ouvrir l'entrée toutes les [`DELAI_NOUVEL_ESSAI`] tant qu'elle
//! n'est pas ouverte. Tant qu'elle ne l'est pas, les canaux ne sont pas fournis et les liens
//! vers ces canaux gardent leur valeur de base.
//! `gain` et `lissage` s'appliquent aux bandes et au niveau ; les attaques sont rendues telles
//! quelles (elles décroissent déjà d'elles-mêmes).

use std::sync::Arc;
use std::time::{Duration, Instant};

use projekt_audio::{EntreeAudio, NOMS_CANAUX};

use crate::{Contexte, Operateur, Params, Resultat, operateur};

/// Canaux continus (bandes et niveau), lissés ; les trois suivants sont les attaques.
const CONTINUS: usize = 4;

/// Délai entre deux tentatives d'ouverture d'une entrée qui n'est pas ouverte.
pub const DELAI_NOUVEL_ESSAI: Duration = Duration::from_secs(2);

/// Vrai si une nouvelle tentative d'ouverture est due (jamais tentée, ou dernière tentative
/// remontant à au moins [`DELAI_NOUVEL_ESSAI`]).
pub fn nouvel_essai_du(derniere: Option<Instant>, maintenant: Instant) -> bool {
    derniere.is_none_or(|t| maintenant.saturating_duration_since(t) >= DELAI_NOUVEL_ESSAI)
}

#[derive(Default)]
struct AnalyseAudio {
    /// Périphérique demandé et son entrée partagée (`None` : en attente d'un nouvel essai).
    entree: Option<(String, Arc<EntreeAudio>)>,
    /// Dernière tentative d'ouverture de l'entrée.
    derniere_tentative: Option<Instant>,
    /// Raison du dernier échec d'ouverture, affichée sur le nœud jusqu'à la prochaine réussite.
    echec: Option<String>,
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
        let maintenant = Instant::now();

        // Changement de périphérique : nouvelle entrée, essai immédiat.
        if self.entree.as_ref().is_some_and(|(p, _)| *p != peripherique) {
            self.entree = None;
            self.derniere_tentative = None;
        }
        // Entrée en échec : on la lâche (un nouvel essai ouvre une entrée neuve, voir `partage`)
        // et on garde la raison pour le panneau.
        if let Some((_, e)) = self.entree.as_ref()
            && !e.ouvert()
            && let Some(motif) = e.erreur()
        {
            self.echec = Some(motif);
            self.entree = None;
        }
        if self.entree.is_none() && nouvel_essai_du(self.derniere_tentative, maintenant) {
            let entree = projekt_audio::partage(&peripherique);
            self.entree = Some((peripherique.clone(), entree));
            self.derniere_tentative = Some(maintenant);
        }
        let nom = if peripherique.is_empty() { "par défaut" } else { peripherique.as_str() };
        let Some((_, entree)) = self.entree.as_ref() else {
            let prochain = self.derniere_tentative.map_or(0.0, |t| {
                DELAI_NOUVEL_ESSAI.saturating_sub(maintenant.saturating_duration_since(t)).as_secs_f32()
            });
            let motif = self.echec.as_deref().unwrap_or("ouverture impossible");
            return Err(format!("entrée audio « {nom} » : {motif} ; nouvel essai dans {prochain:.0} s"));
        };
        if !entree.ouvert() {
            return Err(format!("entrée audio « {nom} » : ouverture en cours"));
        }
        self.echec = None;
        let valeurs = entree.instantane().valeurs();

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
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn nouvel_essai_suit_le_delai() {
        let t0 = Instant::now();
        assert!(nouvel_essai_du(None, t0), "jamais tentée : essai immédiat");
        assert!(!nouvel_essai_du(Some(t0), t0 + Duration::from_millis(1999)));
        assert!(nouvel_essai_du(Some(t0), t0 + DELAI_NOUVEL_ESSAI));
    }

    #[test]
    fn sans_peripherique_l_erreur_est_signalee_et_reessayee() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "audio.analyse");
        param(
            &mut g,
            n,
            "device",
            ParamValue::Texte("projekt-test-peripherique-absent".into()),
        );
        // Le thread d'ouverture échoue vite : l'erreur arrive sur le nœud, sans canaux.
        let mut signale = false;
        for i in 0..500 {
            // Un temps différent à chaque image, comme dans l'application (nœud temporel).
            e.evaluate(g.graph(), i as f32 * 0.016, &[n]).unwrap();
            if e.erreur(n).is_some_and(|m| m.contains("nouvel essai")) {
                signale = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(signale, "erreur sur le nœud : {:?}", e.erreur(n));
        assert!(e.erreur(n).unwrap().contains("projekt-test-peripherique-absent"));
        assert!(e.canaux(n).is_empty(), "pas de canaux sans entrée");
    }
}
