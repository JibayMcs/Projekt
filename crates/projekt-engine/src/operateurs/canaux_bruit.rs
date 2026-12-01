//! `channels.noise` : bruit doux 1D (bruit de valeur interpolé), borné à `[-amplitude, amplitude]`.
//! Déterministe en fonction du temps et de la graine.

use crate::{Contexte, Operateur, Resultat, operateur};

#[derive(Default)]
struct Bruit;

/// Valeur pseudo-aléatoire dans [-1, 1] du point entier `i` pour la graine `graine`.
fn valeur_au_point(i: i64, graine: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9E37_79B1) ^ graine.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h as f32 / u32::MAX as f32 * 2.0 - 1.0
}

/// Bruit de valeur interpolé en fonction de `x` (interpolation en S entre points entiers).
fn bruit(x: f32, graine: u32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let s = f * f * (3.0 - 2.0 * f);
    let (a, b) = (valeur_au_point(i as i64, graine), valeur_au_point(i as i64 + 1, graine));
    a + (b - a) * s
}

impl Operateur for Bruit {
    fn temporel(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let p = ctx.params;
        let graine = p.entier("seed").max(0) as u32;
        let v = bruit(ctx.temps * p.float("speed"), graine) * p.float("amplitude");
        Ok(Resultat::Canaux(vec![("noise".to_string(), v)]))
    }
}

operateur!("channels.noise", Bruit);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn canal(e: &crate::Engine, n: NodeId) -> f32 {
        e.canaux(n).iter().find(|(k, _)| k == "noise").unwrap().1
    }

    #[test]
    fn borne_deterministe_et_variable() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let b = ajouter(&mut g, "channels.noise");
        param(&mut g, b, "amplitude", ParamValue::Float(2.0));
        let mut valeurs = Vec::new();
        for k in 0..50 {
            let t = k as f32 * 0.37;
            e.evaluate(g.graph(), t, &[b]).unwrap();
            let v = canal(&e, b);
            assert!(v.abs() <= 2.0, "{v}");
            valeurs.push(v);
        }
        assert!(valeurs.windows(2).any(|w| w[0] != w[1]));
        e.evaluate(g.graph(), 0.37 * 7.0, &[b]).unwrap();
        assert_eq!(canal(&e, b), valeurs[7]);
    }

    #[test]
    fn amplitude_nulle_donne_zero_et_graine_change_le_bruit() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let b = ajouter(&mut g, "channels.noise");
        param(&mut g, b, "amplitude", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 1.3, &[b]).unwrap();
        assert_eq!(canal(&e, b), 0.0);
        param(&mut g, b, "amplitude", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 1.3, &[b]).unwrap();
        let sans_graine = canal(&e, b);
        crate::tests::entier(&mut g, b, "seed", 42);
        e.evaluate(g.graph(), 1.3, &[b]).unwrap();
        assert_ne!(canal(&e, b), sans_graine);
    }
}
