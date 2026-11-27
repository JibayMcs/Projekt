//! `geometrie.cylindre` : cylindre (rayon, hauteur, segments, divisions, bouchons).

use super::geometrie_commun::{NoeudGeometrie, Producteur, entier_non_negatif};
use crate::geometrie::{self, Geometrie};
use crate::{Contexte, operateur};

#[derive(Default)]
struct Primitive;

impl Producteur for Primitive {
    fn produire(&mut self, ctx: &Contexte<'_>) -> Result<Geometrie, String> {
        let p = &ctx.params;
        Ok(Geometrie::depuis_maillage(geometrie::cylindre(
            p.float("rayon"),
            p.float("hauteur"),
            entier_non_negatif(p, "segments"),
            entier_non_negatif(p, "divisions"),
            p.booleen("bouchons"),
        )))
    }
}

operateur!("geometrie.cylindre", NoeudGeometrie<Primitive>);

#[cfg(test)]
mod tests {
    use super::super::geometrie_commun::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn le_cylindre_a_des_bouchons_par_defaut() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let n = ajouter(&mut g, "geometrie.cylindre");
        param(&mut g, n, "segments", ParamValue::Int(8));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.geometrie(n).expect("géométrie").nb_sommets(), 9 * 2 + 2 * 10);
        param(&mut g, n, "bouchons", ParamValue::Bool(false));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.geometrie(n).expect("géométrie").nb_sommets(), 9 * 2);
    }
}
