//! `valeur.lfo` : oscillateur (sinus, triangle, carré, dent de scie).

use crate::{Contexte, Operateur, Params, Resultat, operateur};

#[derive(Default)]
struct Lfo;

impl Operateur for Lfo {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let p = &ctx.params;
        let (f, amp) = (p.float("frequence"), p.float("amplitude"));
        let phase = (ctx.temps * f).rem_euclid(1.0);
        let brut = match p.entier("forme") {
            1 => 1.0 - 4.0 * (phase - 0.5).abs(),
            2 => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            3 => 2.0 * phase - 1.0,
            _ => (phase * std::f32::consts::TAU).sin(),
        };
        Ok(Resultat::Valeur(brut * amp))
    }
}

operateur!("valeur.lfo", Lfo);
