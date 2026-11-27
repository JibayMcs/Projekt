//! `geometrie.transformation` : position, rotation (degrés, X puis Y puis Z) et échelle d'une
//! géométrie. Le maillage est partagé avec l'entrée : seules les matrices des instances changent.

use std::rc::Rc;

use super::geometrie_commun::{NoeudGeometrie, Producteur};
use crate::geometrie::{Geometrie, Instance, matrice_trs};
use crate::rendu3d::multiplier;
use crate::{Contexte, operateur};

#[derive(Default)]
struct Transformation;

impl Producteur for Transformation {
    const ENTREES: &'static [&'static str] = &["entree"];

    fn produire(&mut self, ctx: &Contexte<'_>) -> Result<Geometrie, String> {
        let entree = ctx.geometrie("entree").ok_or("l'entrée n'a pas de géométrie")?;
        let p = &ctx.params;
        let e = p.float("echelle");
        let m = matrice_trs(
            [p.float("position_x"), p.float("position_y"), p.float("position_z")],
            [p.float("rotation_x"), p.float("rotation_y"), p.float("rotation_z")],
            [e * p.float("echelle_x"), e * p.float("echelle_y"), e * p.float("echelle_z")],
        );
        let instances = entree.instances.iter().map(|i| Instance { matrice: multiplier(&m, &i.matrice), couleur: i.couleur }).collect();
        Ok(Geometrie::avec_instances(Rc::clone(&entree.maillage), instances).heritant_de(&entree))
    }
}

operateur!("geometrie.transformation", NoeudGeometrie<Transformation>);

#[cfg(test)]
mod tests {
    use super::super::geometrie_commun::tests::*;
    use crate::geometrie::transformer_point;
    use crate::tests::*;
    use projekt_graph::ParamValue;
    use std::rc::Rc;

    #[test]
    fn la_transformation_deplace_les_instances_sans_copier_le_maillage() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let cube = ajouter(&mut g, "geometrie.cube");
        let t = ajouter(&mut g, "geometrie.transformation");
        lier(&mut g, cube, t, "entree");
        param(&mut g, t, "position_x", ParamValue::Float(3.0));
        param(&mut g, t, "rotation_z", ParamValue::Float(90.0));
        param(&mut g, t, "echelle", ParamValue::Float(2.0));
        e.evaluate(g.graph(), 0.0, &[t]).unwrap();
        assert_eq!(e.erreur(t), None);
        let (a, b) = (e.geometrie(cube).unwrap().clone(), e.geometrie(t).unwrap().clone());
        assert!(Rc::ptr_eq(&a.maillage, &b.maillage), "les sommets sont partagés");
        // Le point (1, 0, 0) est agrandi (2), tourné de 90 degrés autour de Z (0, 2, 0), puis déplacé.
        let p = transformer_point(&b.instances[0].matrice, [1.0, 0.0, 0.0]);
        assert!((p[0] - 3.0).abs() < 1e-5 && (p[1] - 2.0).abs() < 1e-5 && p[2].abs() < 1e-5, "{p:?}");
        assert!(apercu_dessine(&e, t));
    }

    #[test]
    fn sans_entree_reliee_le_noeud_est_en_erreur() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let t = ajouter(&mut g, "geometrie.transformation");
        e.evaluate(g.graph(), 0.0, &[t]).unwrap();
        assert!(e.erreur(t).is_some_and(|m| m.contains("non reliée")));
    }
}
