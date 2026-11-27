//! `geometrie.fusion` : réunit jusqu'à quatre géométries en un seul maillage (instances
//! appliquées aux sommets ; leur couleur n'est pas conservée).

use super::geometrie_commun::{NoeudGeometrie, Producteur};
use crate::geometrie::{self, Geometrie};
use crate::{Contexte, operateur};

#[derive(Default)]
struct Fusion;

impl Producteur for Fusion {
    const ENTREES: &'static [&'static str] = &["a", "b", "c", "d"];

    fn produire(&mut self, ctx: &Contexte<'_>) -> Result<Geometrie, String> {
        let parties: Vec<&Geometrie> = Self::ENTREES.iter().filter_map(|p| ctx.geometrie(p).map(|g| &**g)).collect();
        if parties.is_empty() {
            return Err("aucune géométrie à fusionner".to_string());
        }
        geometrie::fusionner(&parties)
    }
}

operateur!("geometrie.fusion", NoeudGeometrie<Fusion>);

#[cfg(test)]
mod tests {
    use super::super::geometrie_commun::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn la_fusion_additionne_les_sommets_des_entrees_reliees() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let cube = ajouter(&mut g, "geometrie.cube");
        let plan = ajouter(&mut g, "geometrie.plan");
        param(&mut g, plan, "divisions_x", ParamValue::Int(2));
        param(&mut g, plan, "divisions_z", ParamValue::Int(2));
        let f = ajouter(&mut g, "geometrie.fusion");
        lier(&mut g, cube, f, "a");
        e.evaluate(g.graph(), 0.0, &[f]).unwrap();
        assert_eq!(e.geometrie(f).unwrap().nb_sommets(), 24);
        lier(&mut g, plan, f, "b");
        e.evaluate(g.graph(), 0.0, &[f]).unwrap();
        assert_eq!(e.erreur(f), None);
        let geo = e.geometrie(f).unwrap();
        assert_eq!(geo.nb_sommets(), 24 + 9);
        assert_eq!(geo.maillage.nb_triangles(), 12 + 8);
        assert!(apercu_dessine(&e, f));
    }
}
