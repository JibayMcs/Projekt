//! `canaux.declencheur` : détecte le franchissement à la hausse d'un seuil sur un canal et
//! produit le canal `declencheur` (0 à 1) : une impulsion de durée fixe, ou une enveloppe
//! attaque / maintien / relâche. Le déclenchement repart du niveau courant.

use crate::{Contexte, Operateur, Params, Resultat, operateur};

#[derive(Clone, Copy, Default, PartialEq)]
enum Phase {
    #[default]
    Repos,
    Impulsion {
        debut: f32,
    },
    Attaque {
        debut: f32,
        depart: f32,
    },
    Maintien {
        debut: f32,
    },
    Relache {
        debut: f32,
        depart: f32,
    },
}

#[derive(Default)]
struct Declencheur {
    phase: Phase,
    precedent: Option<f32>,
    temps: Option<f32>,
}

/// Fait avancer la phase jusqu'à l'instant `t` (chaque transition est postérieure à la précédente).
fn avancer(phase: &mut Phase, t: f32, p: &Params<'_>) {
    loop {
        let suivante = match *phase {
            Phase::Repos => None,
            Phase::Impulsion { debut } => (t >= debut + p.float("duree").max(0.0)).then_some(Phase::Repos),
            Phase::Attaque { debut, .. } => {
                let a = p.float("attaque").max(0.0);
                (t >= debut + a).then_some(Phase::Maintien { debut: debut + a })
            }
            Phase::Maintien { debut } => {
                let m = p.float("maintien").max(0.0);
                (t >= debut + m).then_some(Phase::Relache { debut: debut + m, depart: 1.0 })
            }
            Phase::Relache { debut, .. } => (t >= debut + p.float("relache").max(0.0)).then_some(Phase::Repos),
        };
        match suivante {
            Some(s) => *phase = s,
            None => break,
        }
    }
}

/// Niveau (0 à 1) de la phase à l'instant `t`, la phase étant déjà à jour.
fn niveau(phase: Phase, t: f32, p: &Params<'_>) -> f32 {
    let fraction = |debut: f32, duree: f32| if duree <= 0.0 { 1.0 } else { ((t - debut) / duree).clamp(0.0, 1.0) };
    match phase {
        Phase::Repos => 0.0,
        Phase::Impulsion { .. } => 1.0,
        Phase::Attaque { debut, depart } => depart + (1.0 - depart) * fraction(debut, p.float("attaque")),
        Phase::Maintien { .. } => 1.0,
        Phase::Relache { debut, depart } => depart * (1.0 - fraction(debut, p.float("relache"))),
    }
}

impl Operateur for Declencheur {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let p = ctx.params;
        let t = ctx.temps;
        if self.temps.is_none_or(|prec| t < prec) {
            self.phase = Phase::Repos;
            self.precedent = None;
        }
        self.temps = Some(t);
        let canal = p.texte("canal");
        let valeur = ctx
            .canal("entree", &canal)
            .ok_or_else(|| format!("canal « {canal} » absent de l'entrée"))?;
        let seuil = p.float("seuil");
        avancer(&mut self.phase, t, &p);
        if self.precedent.is_some_and(|prec| prec < seuil) && valeur >= seuil {
            let depart = niveau(self.phase, t, &p);
            self.phase = if p.entier("mode") == 0 {
                Phase::Impulsion { debut: t }
            } else {
                Phase::Attaque { debut: t, depart }
            };
            avancer(&mut self.phase, t, &p);
        }
        self.precedent = Some(valeur);
        Ok(Resultat::Canaux(vec![("declencheur".to_string(), niveau(self.phase, t, &p))]))
    }
}

operateur!("canaux.declencheur", Declencheur);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn assert_proche(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn sortie(e: &crate::Engine, n: NodeId) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == "declencheur").unwrap().1
    }

    /// Constante `x` (0 puis 1 au déclenchement) reliée au déclencheur, canal suivi `x`.
    fn montage(g: &mut History, mode: i32) -> (NodeId, NodeId) {
        let c = ajouter(g, "canaux.constante");
        param(g, c, "canaux", ParamValue::Texte("x = 0".into()));
        let d = ajouter(g, "canaux.declencheur");
        param(g, d, "canal", ParamValue::Texte("x".into()));
        param(g, d, "seuil", ParamValue::Float(0.5));
        crate::tests::entier(g, d, "mode", mode);
        lier(g, c, d, "entree");
        (c, d)
    }

    #[test]
    fn impulsion_sur_franchissement_de_seuil() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let (c, d) = montage(&mut g, 0);
        param(&mut g, d, "duree", ParamValue::Float(0.25));
        e.evaluate(g.graph(), 0.0, &[d]).unwrap();
        assert_proche(sortie(&e, d), 0.0);
        param(&mut g, c, "canaux", ParamValue::Texte("x = 1".into()));
        e.evaluate(g.graph(), 1.0, &[d]).unwrap();
        assert_proche(sortie(&e, d), 1.0);
        e.evaluate(g.graph(), 1.2, &[d]).unwrap();
        assert_proche(sortie(&e, d), 1.0);
        e.evaluate(g.graph(), 1.25, &[d]).unwrap();
        assert_proche(sortie(&e, d), 0.0);
    }

    #[test]
    fn enveloppe_attaque_maintien_relache() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let (c, d) = montage(&mut g, 1);
        param(&mut g, d, "attaque", ParamValue::Float(1.0));
        param(&mut g, d, "maintien", ParamValue::Float(1.0));
        param(&mut g, d, "relache", ParamValue::Float(2.0));
        e.evaluate(g.graph(), 0.0, &[d]).unwrap();
        param(&mut g, c, "canaux", ParamValue::Texte("x = 1".into()));
        e.evaluate(g.graph(), 1.0, &[d]).unwrap();
        assert_proche(sortie(&e, d), 0.0);
        e.evaluate(g.graph(), 1.5, &[d]).unwrap();
        assert_proche(sortie(&e, d), 0.5);
        e.evaluate(g.graph(), 2.0, &[d]).unwrap();
        assert_proche(sortie(&e, d), 1.0);
        e.evaluate(g.graph(), 2.5, &[d]).unwrap();
        assert_proche(sortie(&e, d), 1.0);
        e.evaluate(g.graph(), 3.5, &[d]).unwrap();
        assert_proche(sortie(&e, d), 0.75);
        e.evaluate(g.graph(), 5.0, &[d]).unwrap();
        assert_proche(sortie(&e, d), 0.0);
    }

    #[test]
    fn canal_absent_signale() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let (_, d) = montage(&mut g, 0);
        param(&mut g, d, "canal", ParamValue::Texte("absent".into()));
        e.evaluate(g.graph(), 0.0, &[d]).unwrap();
        assert!(e.erreur(d).unwrap().contains("absent"));
    }
}
