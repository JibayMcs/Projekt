//! `geometry.torus` : tore (rayon, rayon du tube, segments, sections).

use super::geometrie_commun::{NoeudGeometrie, Producteur, entier_non_negatif};
use crate::geometrie::{self, Geometrie};
use crate::{Contexte, operateur};

#[derive(Default)]
struct Primitive;

impl Producteur for Primitive {
    fn produire(&mut self, ctx: &Contexte<'_>) -> Result<Geometrie, String> {
        let p = &ctx.params;
        Ok(Geometrie::depuis_maillage(geometrie::tore(
            p.float("radius"),
            p.float("tube_radius"),
            entier_non_negatif(p, "segments"),
            entier_non_negatif(p, "sections"),
        )))
    }
}

operateur!("geometry.torus", NoeudGeometrie<Primitive>);

#[cfg(test)]
mod tests {
    use super::super::geometrie_commun::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn le_tore_a_ses_sommets() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let n = ajouter(&mut g, "geometry.torus");
        param(&mut g, n, "segments", ParamValue::Int(12));
        param(&mut g, n, "sections", ParamValue::Int(6));
        param(&mut g, n, "preview_mode", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.erreur(n), None);
        assert_eq!(e.geometrie(n).expect("géométrie").nb_sommets(), 13 * 7);
        assert!(apercu_dessine(&e, n), "aperçu en fil de fer");
    }
}
