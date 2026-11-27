//! `ableton.transport` : lecture, tempo, position et phases du transport de Live.
//! Canaux : `playing` (0/1), `bpm`, `beats` (position en noires), `beat` et `bar` (phases
//! de 0 à 1 dans la noire et dans la mesure), `pulse` (1 à chaque temps, décroît en `relache`).
//! Sans état Ableton, tous les canaux valent 0.

use crate::{Contexte, Operateur, Params, Resultat, operateur};

const CANAUX: [&str; 6] = ["playing", "bpm", "beats", "beat", "bar", "pulse"];

#[derive(Default)]
struct Transport;

impl Operateur for Transport {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let valeurs = match ctx.ableton {
            Some(s) => {
                let t = s.transport();
                [
                    if t.playing { 1.0 } else { 0.0 },
                    t.bpm,
                    s.position() as f32,
                    s.beat(),
                    s.bar(),
                    s.pulse(ctx.params.float("relache")),
                ]
            }
            None => [0.0; 6],
        };
        Ok(Resultat::Canaux(CANAUX.iter().zip(valeurs).map(|(nom, v)| (nom.to_string(), v)).collect()))
    }
}

operateur!("ableton.transport", Transport);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};
    use std::time::{Duration, Instant};

    fn assert_proche(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn canal(e: &crate::Engine, n: NodeId, nom: &str) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == nom).unwrap().1
    }

    #[test]
    fn transport_simule_avec_phases_et_pulse() {
        let Some(mut e) = moteur() else { return };
        let t0 = Instant::now();
        // 120 BPM, 4/4, lecture à partir de la position 10 noires.
        let etat =
            ableton_simule(t0, &[(Duration::ZERO, msg_transport(true, 120.0, 10.0, 4, 4))], Duration::from_millis(250));
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "ableton.transport");
        param(&mut g, n, "relache", ParamValue::Float(0.5));
        e.set_ableton(Some(etat));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        // 250 ms plus tard : à 120 BPM une noire dure 0,5 s, donc position 10,5 noires.
        assert_proche(canal(&e, n, "playing"), 1.0);
        assert_proche(canal(&e, n, "bpm"), 120.0);
        assert_proche(canal(&e, n, "beats"), 10.5);
        assert_proche(canal(&e, n, "beat"), 0.5);
        // Mesure de 4 noires : 10,5 / 4 = 2,625 mesures, phase 0,625.
        assert_proche(canal(&e, n, "bar"), 0.625);
        // Pulse : 0,25 s dans la noire (0,5 s), relâche 0,5 s => 0,5.
        assert_proche(canal(&e, n, "pulse"), 0.5);
    }

    #[test]
    fn transport_a_l_arret_sans_extrapolation() {
        let Some(mut e) = moteur() else { return };
        let t0 = Instant::now();
        let etat =
            ableton_simule(t0, &[(Duration::ZERO, msg_transport(false, 90.0, 6.0, 3, 4))], Duration::from_secs(3));
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "ableton.transport");
        e.set_ableton(Some(etat));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "playing"), 0.0);
        assert_proche(canal(&e, n, "beats"), 6.0);
        assert_proche(canal(&e, n, "beat"), 0.0);
        // Mesure de 3 noires : 6 / 3 = 2 mesures entières.
        assert_proche(canal(&e, n, "bar"), 0.0);
        // À l'arrêt sur un temps (position entière), le pulse vaut 1.
        assert_proche(canal(&e, n, "pulse"), 1.0);
    }

    #[test]
    fn sans_etat_ableton_valeurs_neutres() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "ableton.transport");
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        for nom in ["playing", "bpm", "beats", "beat", "bar", "pulse"] {
            assert_proche(canal(&e, n, nom), 0.0);
        }
        assert!(e.erreur(n).is_none());
    }

    #[test]
    fn nouvel_etat_recalcule_a_temps_identique() {
        let Some(mut e) = moteur() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "ableton.transport");
        e.set_ableton(Some(ableton_simule(
            t0,
            &[(Duration::ZERO, msg_transport(true, 120.0, 0.0, 4, 4))],
            Duration::ZERO,
        )));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "bpm"), 120.0);
        // Même temps, nouvel état : le nœud doit être recalculé.
        e.set_ableton(Some(ableton_simule(
            t0,
            &[(Duration::ZERO, msg_transport(true, 140.0, 0.0, 4, 4))],
            Duration::ZERO,
        )));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "bpm"), 140.0);
    }
}
