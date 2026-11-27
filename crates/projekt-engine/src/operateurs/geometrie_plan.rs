//! `geometrie.plan` : plan subdivisé sur XZ.

use super::geometrie_commun::{NoeudGeometrie, Producteur, entier_non_negatif};
use crate::geometrie::{self, Geometrie};
use crate::{Contexte, operateur};

#[derive(Default)]
struct Primitive;

impl Producteur for Primitive {
    fn produire(&mut self, ctx: &Contexte<'_>) -> Result<Geometrie, String> {
        let p = &ctx.params;
        Ok(Geometrie::depuis_maillage(geometrie::plan(
            p.float("largeur"),
            p.float("profondeur"),
            entier_non_negatif(p, "divisions_x"),
            entier_non_negatif(p, "divisions_z"),
        )))
    }
}

operateur!("geometrie.plan", NoeudGeometrie<Primitive>);

#[cfg(test)]
mod tests {
    use super::super::geometrie_commun::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn le_plan_est_subdivise() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let n = ajouter(&mut g, "geometrie.plan");
        param(&mut g, n, "divisions_x", ParamValue::Int(3));
        param(&mut g, n, "divisions_z", ParamValue::Int(2));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let geo = e.geometrie(n).expect("géométrie");
        assert_eq!(geo.nb_sommets(), 4 * 3);
        assert_eq!(geo.maillage.nb_triangles(), 12);
    }
}
