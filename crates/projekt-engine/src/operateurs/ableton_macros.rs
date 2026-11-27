//! `ableton.macros` : les huit macros d'un slot Ableton (canaux `macro1` à `macro8`, 0 à 1).
//! Sans état Ableton, elles valent 0.

use crate::ableton::slot;
use crate::{Contexte, Operateur, Params, Resultat, operateur};

#[derive(Default)]
struct Macros;

impl Operateur for Macros {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let slot = slot(&ctx.params);
        let canaux = (1..=8u8)
            .map(|i| {
                let v = ctx.ableton.map_or(0.0, |s| s.macro_value(slot, i));
                (format!("macro{i}"), v)
            })
            .collect();
        Ok(Resultat::Canaux(canaux))
    }
}

operateur!("ableton.macros", Macros);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, registry};
    use std::time::{Duration, Instant};

    fn assert_proche(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn canal(e: &crate::Engine, n: NodeId, nom: &str) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == nom).unwrap().1
    }

    #[test]
    fn huit_macros_du_slot_choisi() {
        let Some(mut e) = moteur() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "ableton.macros");
        crate::tests::entier(&mut g, n, "slot", 3);
        let etat = ableton_simule(
            t0,
            &[
                (Duration::ZERO, msg_macro(3, 1, 0.2)),
                (Duration::ZERO, msg_macro(3, 8, 0.75)),
                (Duration::ZERO, msg_macro(2, 4, 0.9)),
            ],
            Duration::from_millis(10),
        );
        e.set_ableton(Some(etat));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "macro1"), 0.2);
        assert_proche(canal(&e, n, "macro2"), 0.0);
        assert_proche(canal(&e, n, "macro8"), 0.75);
        // Le slot 2 n'a pas été lu : sa macro 4 n'apparaît pas sur le slot 3.
        assert_proche(canal(&e, n, "macro4"), 0.0);
        assert_eq!(e.canaux(n).len(), 8);
        // Changer de slot change les valeurs.
        crate::tests::entier(&mut g, n, "slot", 2);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_proche(canal(&e, n, "macro4"), 0.9);
        assert_proche(canal(&e, n, "macro8"), 0.0);
    }

    #[test]
    fn categorie_ableton() {
        assert_eq!(registry().get("ableton.macros").unwrap().categorie, "Ableton");
    }

    #[test]
    fn sans_etat_ableton_valeurs_neutres() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "ableton.macros");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.canaux(n).len(), 8);
        assert!(e.canaux(n).iter().all(|(_, v)| *v == 0.0));
    }
}
