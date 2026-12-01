//! `channels.smoothing` : lag de montée et de descente (constantes de temps, en secondes), puis
//! filtre passe-bas du premier ordre. L'état (valeur précédente de chaque canal) vit dans
//! l'opérateur ; à un retour arrière du temps, le lissage repart de la valeur d'entrée.

use std::f32::consts::TAU;

use crate::{Contexte, Operateur, Params, Resultat, operateur};

#[derive(Clone)]
struct EtatCanal {
    nom: String,
    lag: f32,
    bas: f32,
}

#[derive(Default)]
struct Lissage {
    etat: Vec<EtatCanal>,
    temps: Option<f32>,
}

fn lag_montee_descente(params: &Params<'_>) -> (f32, f32) {
    (params.float("rise").max(0.0), params.float("fall").max(0.0))
}

impl Operateur for Lissage {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let (montee, descente) = lag_montee_descente(&ctx.params);
        let passe_bas = ctx.params.float("low_pass").max(0.0);
        let reinit = self.temps.is_none_or(|t| ctx.temps < t);
        let dt = match self.temps {
            Some(t) if !reinit => ctx.temps - t,
            _ => 0.0,
        };
        let mut nouvel_etat = Vec::new();
        let mut sortie = Vec::new();
        for (nom, cible) in ctx.canaux("input") {
            let precedent = if reinit { None } else { self.etat.iter().find(|e| &e.nom == nom) };
            let (lag, bas) = match precedent {
                None => (*cible, *cible),
                Some(e) => {
                    let tau = if *cible > e.lag { montee } else { descente };
                    let lag = if tau <= 0.0 { *cible } else { e.lag + (cible - e.lag) * (1.0 - (-dt / tau).exp()) };
                    let bas = if passe_bas > 0.0 {
                        let alpha = 1.0 - (-TAU * passe_bas * dt).exp();
                        e.bas + (lag - e.bas) * alpha
                    } else {
                        lag
                    };
                    (lag, bas)
                }
            };
            nouvel_etat.push(EtatCanal { nom: nom.clone(), lag, bas });
            sortie.push((nom.clone(), bas));
        }
        self.etat = nouvel_etat;
        self.temps = Some(ctx.temps);
        Ok(Resultat::Canaux(sortie))
    }
}

operateur!("channels.smoothing", Lissage);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn assert_proche(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-3, "{a} != {b}");
    }

    fn canal(e: &crate::Engine, n: projekt_graph::NodeId, nom: &str) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == nom).unwrap().1
    }

    #[test]
    fn lag_de_montee_suit_la_constante_de_temps() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
        let l = ajouter(&mut g, "channels.smoothing");
        param(&mut g, l, "rise", ParamValue::Float(1.0));
        lier(&mut g, c, l, "input");
        e.evaluate(g.graph(), 0.0, &[l]).unwrap();
        assert_proche(canal(&e, l, "x"), 0.0);
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        e.evaluate(g.graph(), 1.0, &[l]).unwrap();
        assert_proche(canal(&e, l, "x"), 1.0 - (-1.0f32).exp());
        e.evaluate(g.graph(), 2.0, &[l]).unwrap();
        assert_proche(canal(&e, l, "x"), 1.0 - (-2.0f32).exp());
    }

    #[test]
    fn lag_de_descente_distinct_de_la_montee() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        let l = ajouter(&mut g, "channels.smoothing");
        param(&mut g, l, "rise", ParamValue::Float(0.0));
        param(&mut g, l, "fall", ParamValue::Float(2.0));
        lier(&mut g, c, l, "input");
        e.evaluate(g.graph(), 0.0, &[l]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
        e.evaluate(g.graph(), 2.0, &[l]).unwrap();
        assert_proche(canal(&e, l, "x"), (-1.0f32).exp());
    }

    #[test]
    fn passe_bas_premier_ordre() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
        let l = ajouter(&mut g, "channels.smoothing");
        param(&mut g, l, "low_pass", ParamValue::Float(1.0));
        lier(&mut g, c, l, "input");
        e.evaluate(g.graph(), 0.0, &[l]).unwrap();
        param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
        e.evaluate(g.graph(), 0.1, &[l]).unwrap();
        assert_proche(canal(&e, l, "x"), 1.0 - (-0.2 * std::f32::consts::PI).exp());
    }

    /// Même durée (1 s) évaluée à 30, 60 et 144 i/s : même valeur (le lissage dépend du
    /// temps écoulé, pas du nombre d'images).
    #[test]
    fn meme_rendu_a_30_60_et_144_images_par_seconde() {
        let Some(mut e) = moteur() else { return };
        let mut resultats = Vec::new();
        for cadence in [30u32, 60, 144] {
            let mut g = History::new(Graph::new());
            let c = ajouter(&mut g, "channels.constant");
            param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
            let l = ajouter(&mut g, "channels.smoothing");
            param(&mut g, l, "rise", ParamValue::Float(1.0));
            param(&mut g, l, "low_pass", ParamValue::Float(0.5));
            lier(&mut g, c, l, "input");
            // Départ à 0 : la valeur initiale est l'entrée, donc on démarre sur x = 0.
            param(&mut g, c, "channels", ParamValue::Text("x = 0".into()));
            e.evaluate(g.graph(), 0.0, &[l]).unwrap();
            param(&mut g, c, "channels", ParamValue::Text("x = 1".into()));
            for i in 1..=cadence {
                e.evaluate(g.graph(), i as f32 / cadence as f32, &[l]).unwrap();
            }
            resultats.push(canal(&e, l, "x"));
        }
        // Tolérance d'un centième : le passe-bas est discrétisé, son erreur reste de l'ordre du pas.
        for (cadence, r) in [30, 60, 144].iter().zip(&resultats) {
            assert!((r - resultats[1]).abs() < 1e-2, "{cadence} i/s : {r}, 60 i/s : {}", resultats[1]);
        }
    }
}
