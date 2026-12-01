//! `geometry.cube` : cube ou pavé, faces subdivisables.

use super::geometrie_commun::{NoeudGeometrie, Producteur, entier_non_negatif};
use crate::geometrie::{self, Geometrie};
use crate::{Contexte, operateur};

#[derive(Default)]
struct Primitive;

impl Producteur for Primitive {
    fn produire(&mut self, ctx: &Contexte<'_>) -> Result<Geometrie, String> {
        let p = &ctx.params;
        Ok(Geometrie::depuis_maillage(geometrie::cube(
            [p.float("size_x"), p.float("size_y"), p.float("size_z")],
            entier_non_negatif(p, "divisions"),
        )))
    }
}

operateur!("geometry.cube", NoeudGeometrie<Primitive>);

#[cfg(test)]
mod tests {
    use super::super::geometrie_commun::tests::*;
    use crate::tests::*;

    #[test]
    fn le_cube_a_24_sommets_et_12_triangles() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let n = ajouter(&mut g, "geometry.cube");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let geo = e.geometrie(n).expect("géométrie");
        assert_eq!((geo.nb_sommets(), geo.maillage.nb_triangles()), (24, 12));
        assert!(apercu_dessine(&e, n));
    }
}
