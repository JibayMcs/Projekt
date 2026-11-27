//! `geometrie.materiau` : pose un matériau sur la géométrie d'entrée. Les textures reliées
//! (couleur, émission, déplacement) sont lues par le nœud Rendu 3D. Le maillage reste partagé.

use std::rc::Rc;

use crate::materiau::Materiau;
use crate::{Contexte, Operateur, Resultat, operateur};

#[derive(Default)]
struct PoseMateriau;

impl Operateur for PoseMateriau {
    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let entree = ctx.geometrie("geometrie").ok_or("l'entrée n'a pas de géométrie")?;
        let p = ctx.params;
        let e = p.couleur("emission_couleur");
        let k = p.float("emission_intensite").max(0.0);
        let shader = p.texte("shader");
        let materiau = Materiau {
            couleur: p.couleur("couleur"),
            texture_couleur: ctx.texture("couleur").map(|t| t.vue.clone()),
            emission: [e[0] * k, e[1] * k, e[2] * k],
            texture_emission: ctx.texture("emission").map(|t| t.vue.clone()),
            rugosite: p.float("rugosite").clamp(0.0, 1.0),
            deplacement: p.float("deplacement"),
            texture_deplacement: ctx.texture("deplacement").map(|t| t.vue.clone()),
            shader: (!shader.trim().is_empty()).then_some(shader),
        };
        // Toujours une nouvelle valeur : une texture reliée a pu changer sans que les
        // paramètres changent, et le rendu doit relire ses vues.
        Ok(Resultat::Geometrie(Rc::new(entree.avec_materiau(materiau))))
    }
}

operateur!("geometrie.materiau", PoseMateriau);

#[cfg(test)]
mod tests {
    use super::super::geometrie_commun::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn le_materiau_se_pose_sans_copier_le_maillage() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let s = ajouter(&mut g, "geometrie.sphere");
        let m = ajouter(&mut g, "geometrie.materiau");
        lier(&mut g, s, m, "geometrie");
        param(&mut g, m, "emission_intensite", ParamValue::Float(2.0));
        param(&mut g, m, "rugosite", ParamValue::Float(0.1));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        assert_eq!(e.erreur(m), None);
        let (amont, geo) = (e.geometrie(s).unwrap().clone(), e.geometrie(m).unwrap());
        assert!(std::rc::Rc::ptr_eq(&amont.maillage, &geo.maillage));
        let mat = geo.materiau.as_ref().expect("matériau");
        assert_eq!(mat.emission, [2.0; 3]);
        assert!((mat.rugosite - 0.1).abs() < 1e-6);
        assert!(mat.emet());
    }
}
