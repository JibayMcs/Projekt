//! `ableton.niveau` : niveaux RMS et crête d'un slot Ableton (canaux `rms` et `peak`, 0 à 1).
//! Sans état Ableton, ils valent 0.

use crate::ableton::slot;
use crate::{Contexte, Operateur, Params, Resultat, operateur};

#[derive(Default)]
struct Niveau;

impl Operateur for Niveau {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let slot = slot(&ctx.params);
        let (rms, peak) = ctx.ableton.map_or((0.0, 0.0), |s| (s.level_rms(slot), s.level_peak(slot)));
        Ok(Resultat::Canaux(vec![("rms".to_string(), rms), ("peak".to_string(), peak)]))
    }
}

operateur!("ableton.niveau", Niveau);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId};
    use std::time::{Duration, Instant};

    fn assert_proche(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn canal(e: &crate::Engine, n: NodeId, nom: &str) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == nom).unwrap().1
    }

    #[test]
    fn rms_et_crete_du_slot() {
        let Some(mut e) = moteur() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "ableton.niveau");
        crate::tests::entier(&mut g, n, "slot", 2);
        let etat = ableton_simule(t0, &[(Duration::ZERO, msg_niveau(2, 0.2, 0.9))], Duration::ZERO);
        e.set_ableton(Some(etat));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "rms"), 0.2);
        assert_proche(canal(&e, n, "peak"), 0.9);
        // Un autre slot est silencieux.
        crate::tests::entier(&mut g, n, "slot", 1);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "rms"), 0.0);
        assert_proche(canal(&e, n, "peak"), 0.0);
    }

    #[test]
    fn sans_etat_ableton_valeurs_neutres() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "ableton.niveau");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "rms"), 0.0);
        assert_proche(canal(&e, n, "peak"), 0.0);
    }
}
