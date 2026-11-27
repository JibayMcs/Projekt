//! `canaux.horloge` : temps, battements et mesures dérivés d'un tempo (BPM, noires par
//! minute) et d'une signature. Un battement dure `60 / tempo * 4 / dénominateur` secondes.
//! Déterministe en fonction du temps : pas d'état, donc export hors ligne reproductible.

use crate::{Contexte, Operateur, Resultat, operateur};

#[derive(Default)]
struct Horloge;

impl Operateur for Horloge {
    fn temporel(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let p = ctx.params;
        let tempo = p.float("tempo").max(f32::MIN_POSITIVE);
        let numerateur = p.float("numerateur").max(1.0);
        let denominateur = p.float("denominateur").max(1.0);
        let duree_battement = 60.0 / tempo * 4.0 / denominateur;
        let battements = ctx.temps / duree_battement;
        let mesures = battements / numerateur;
        Ok(Resultat::Canaux(vec![
            ("temps".to_string(), ctx.temps),
            ("battement".to_string(), battements),
            ("mesure".to_string(), mesures),
            ("phase_battement".to_string(), battements.rem_euclid(1.0)),
            ("phase_mesure".to_string(), mesures.rem_euclid(1.0)),
        ]))
    }
}

operateur!("canaux.horloge", Horloge);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn assert_proche(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }

    fn canal(e: &crate::Engine, n: NodeId, nom: &str) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == nom).unwrap().1
    }

    #[test]
    fn tempo_et_signature_4_4() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let h = ajouter(&mut g, "canaux.horloge");
        param(&mut g, h, "tempo", ParamValue::Float(120.0));
        e.evaluate(g.graph(), 1.25, &[h]).unwrap();
        // 120 BPM en 4/4 : un battement = 0,5 s, une mesure = 2 s.
        assert_proche(canal(&e, h, "temps"), 1.25);
        assert_proche(canal(&e, h, "battement"), 2.5);
        assert_proche(canal(&e, h, "mesure"), 0.625);
        assert_proche(canal(&e, h, "phase_battement"), 0.5);
        assert_proche(canal(&e, h, "phase_mesure"), 0.625);
    }

    #[test]
    fn signature_6_8_et_retour_a_zero() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let h = ajouter(&mut g, "canaux.horloge");
        param(&mut g, h, "tempo", ParamValue::Float(120.0));
        crate::tests::entier(&mut g, h, "numerateur", 6);
        crate::tests::entier(&mut g, h, "denominateur", 8);
        // Croche = 0,25 s à 120 BPM ; une mesure de 6/8 = 1,5 s.
        e.evaluate(g.graph(), 0.75, &[h]).unwrap();
        assert_proche(canal(&e, h, "battement"), 3.0);
        assert_proche(canal(&e, h, "mesure"), 0.5);
        assert_proche(canal(&e, h, "phase_mesure"), 0.5);
        e.evaluate(g.graph(), 0.0, &[h]).unwrap();
        assert_proche(canal(&e, h, "phase_battement"), 0.0);
    }
}
