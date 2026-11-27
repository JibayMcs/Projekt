//! `ableton.presence` : 1 si le plugin Projekt Link du slot Ableton est connecté (dernier
//! `hello` il y a moins de 5 s), 0 sinon. Canal `presence`. Sans état Ableton, 0.

use crate::ableton::slot;
use crate::{Contexte, Operateur, Params, Resultat, operateur};

#[derive(Default)]
struct Presence;

impl Operateur for Presence {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let slot = slot(&ctx.params);
        let presente = ctx.ableton.is_some_and(|s| s.present(slot));
        Ok(Resultat::Canaux(vec![("presence".to_string(), if presente { 1.0 } else { 0.0 })]))
    }
}

operateur!("ableton.presence", Presence);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId};
    use std::time::{Duration, Instant};

    fn canal(e: &crate::Engine, n: NodeId, nom: &str) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == nom).unwrap().1
    }

    #[test]
    fn presence_expire_apres_cinq_secondes() {
        let Some(mut e) = moteur() else { return };
        let t0 = Instant::now();
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "ableton.presence");
        let etat = ableton_simule(t0, &[(Duration::ZERO, msg_hello(1))], Duration::from_secs(1));
        e.set_ableton(Some(etat.clone()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(canal(&e, n, "presence"), 1.0);
        e.set_ableton(Some(projekt_link::LinkSnapshot { at: t0 + Duration::from_secs(6), ..etat }));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(canal(&e, n, "presence"), 0.0);
    }

    #[test]
    fn sans_etat_ableton_absent() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let n = ajouter(&mut g, "ableton.presence");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(canal(&e, n, "presence"), 0.0);
    }
}
