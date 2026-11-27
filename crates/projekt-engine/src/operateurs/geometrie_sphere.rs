//! `geometrie.sphere` : sphère (rayon, segments, anneaux), uv sans couture.

use super::geometrie_commun::{NoeudGeometrie, Producteur, entier_non_negatif};
use crate::geometrie::{self, Geometrie};
use crate::{Contexte, operateur};

#[derive(Default)]
struct Primitive;

impl Producteur for Primitive {
    fn produire(&mut self, ctx: &Contexte<'_>) -> Result<Geometrie, String> {
        let p = &ctx.params;
        Ok(Geometrie::depuis_maillage(geometrie::sphere(
            p.float("rayon"),
            entier_non_negatif(p, "segments"),
            entier_non_negatif(p, "anneaux"),
        )))
    }
}

operateur!("geometrie.sphere", NoeudGeometrie<Primitive>);

#[cfg(test)]
mod tests {
    use super::super::geometrie_commun::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn la_sphere_a_ses_sommets_et_son_apercu() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let s = ajouter(&mut g, "geometrie.sphere");
        param(&mut g, s, "segments", ParamValue::Int(10));
        param(&mut g, s, "anneaux", ParamValue::Int(5));
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert_eq!(e.erreur(s), None);
        let geo = e.geometrie(s).expect("géométrie");
        assert_eq!(geo.nb_sommets(), 11 * 6);
        assert_eq!(geo.nb_instances(), 1);
        assert!(apercu_dessine(&e, s), "l'aperçu doit montrer la sphère");
    }
}
