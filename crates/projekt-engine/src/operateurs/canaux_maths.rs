//! `channels.math` : opération sur chaque canal de `a`. L'opérande vient de l'entrée `b` (même
//! nom de canal, sinon son premier canal) ou, sans `b`, du paramètre `operande`.

use crate::{Contexte, Operateur, Resultat, operateur};

#[derive(Default)]
struct Maths;

/// Calcule `x op y`. `plage` = (entrée min, entrée max, sortie min, sortie max) pour l'opération
/// « Plage ». Division par zéro et résultat non fini donnent 0.
fn calculer(op: i32, x: f32, y: f32, plage: [f32; 4]) -> f32 {
    let r = match op {
        0 => x + y,
        1 => x - y,
        2 => x * y,
        3 => {
            if y == 0.0 {
                0.0
            } else {
                x / y
            }
        }
        4 => x.min(y),
        5 => x.max(y),
        6 => {
            let [emin, emax, smin, smax] = plage;
            if emax == emin { smin } else { smin + (x - emin) / (emax - emin) * (smax - smin) }
        }
        7 => x.powf(y),
        8 => x.abs(),
        _ => x,
    };
    if r.is_finite() { r } else { 0.0 }
}

impl Operateur for Maths {
    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let p = ctx.params;
        let (op, operande) = (p.entier("operation"), p.float("operand"));
        let plage = [p.float("input_min"), p.float("input_max"), p.float("output_min"), p.float("output_max")];
        let b = ctx.canaux("b");
        let sortie = ctx
            .canaux("a")
            .iter()
            .map(|(nom, x)| {
                let y = ctx.canal("b", nom).or(b.first().map(|(_, v)| *v)).unwrap_or(operande);
                (nom.clone(), calculer(op, *x, y, plage))
            })
            .collect();
        Ok(Resultat::Canaux(sortie))
    }
}

operateur!("channels.math", Maths);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn assert_proche(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }

    fn canal(e: &crate::Engine, n: NodeId, nom: &str) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == nom).unwrap_or_else(|| panic!("canal {nom} absent")).1
    }

    /// Constante `x = 2; y = -3` reliée à `a` d'un nouveau maths. Renvoie (graphe, maths).
    fn chaine(g: &mut History, operation: i32, operande: f32) -> NodeId {
        let c = ajouter(g, "channels.constant");
        param(g, c, "channels", ParamValue::Text("x = 2; y = -3".into()));
        let m = ajouter(g, "channels.math");
        crate::tests::entier(g, m, "operation", operation);
        param(g, m, "operand", ParamValue::Float(operande));
        lier(g, c, m, "a");
        m
    }

    #[test]
    fn addition_multiplication_avec_operande() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let m = chaine(&mut g, 0, 3.0);
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_proche(canal(&e, m, "x"), 5.0);
        assert_proche(canal(&e, m, "y"), 0.0);
        param(&mut g, m, "operation", ParamValue::Int(2));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_proche(canal(&e, m, "x"), 6.0);
        assert_proche(canal(&e, m, "y"), -9.0);
    }

    #[test]
    fn soustraction_division_et_division_par_zero() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let m = chaine(&mut g, 1, 4.0);
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_proche(canal(&e, m, "x"), -2.0);
        param(&mut g, m, "operation", ParamValue::Int(3));
        param(&mut g, m, "operand", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_proche(canal(&e, m, "x"), 0.0);
        param(&mut g, m, "operand", ParamValue::Float(-2.0));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_proche(canal(&e, m, "x"), -1.0);
    }

    #[test]
    fn minimum_maximum_puissance_valeur_absolue() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let m = chaine(&mut g, 4, 1.0);
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_proche(canal(&e, m, "x"), 1.0);
        assert_proche(canal(&e, m, "y"), -3.0);
        param(&mut g, m, "operation", ParamValue::Int(5));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_proche(canal(&e, m, "y"), 1.0);
        param(&mut g, m, "operation", ParamValue::Int(7));
        param(&mut g, m, "operand", ParamValue::Float(3.0));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_proche(canal(&e, m, "x"), 8.0);
        param(&mut g, m, "operation", ParamValue::Int(8));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_proche(canal(&e, m, "y"), 3.0);
    }

    #[test]
    fn plage_d_entree_vers_plage_de_sortie() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "channels.constant");
        param(&mut g, c, "channels", ParamValue::Text("x = 5; y = 10".into()));
        let m = ajouter(&mut g, "channels.math");
        crate::tests::entier(&mut g, m, "operation", 6);
        param(&mut g, m, "input_min", ParamValue::Float(0.0));
        param(&mut g, m, "input_max", ParamValue::Float(10.0));
        param(&mut g, m, "output_min", ParamValue::Float(-1.0));
        param(&mut g, m, "output_max", ParamValue::Float(1.0));
        lier(&mut g, c, m, "a");
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_proche(canal(&e, m, "x"), 0.0);
        assert_proche(canal(&e, m, "y"), 1.0);
    }

    #[test]
    fn deux_entrees_appariees_par_nom() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let a = ajouter(&mut g, "channels.constant");
        param(&mut g, a, "channels", ParamValue::Text("x = 2; y = -3".into()));
        let b = ajouter(&mut g, "channels.constant");
        param(&mut g, b, "channels", ParamValue::Text("y = 10; x = 1".into()));
        let m = ajouter(&mut g, "channels.math");
        lier(&mut g, a, m, "a");
        lier(&mut g, b, m, "b");
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_proche(canal(&e, m, "x"), 3.0);
        assert_proche(canal(&e, m, "y"), 7.0);
    }
}
