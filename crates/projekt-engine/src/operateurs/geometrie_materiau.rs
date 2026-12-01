//! `geometry.material` : pose un matériau sur la géométrie d'entrée. Les textures reliées
//! (couleur, émission, déplacement) sont lues par le nœud Rendu 3D. Le maillage reste partagé.

use std::rc::Rc;

use crate::materiau::Materiau;
use crate::{Contexte, Operateur, Resultat, operateur};

#[derive(Default)]
struct PoseMateriau;

impl Operateur for PoseMateriau {
    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let entree = ctx.geometrie("geometry").ok_or("l'entrée n'a pas de géométrie")?;
        let p = ctx.params;
        let e = p.couleur("emission_color");
        let k = p.float("emission_intensity").max(0.0);
        let shader = p.texte("shader");
        let materiau = Materiau {
            couleur: p.couleur("color"),
            texture_couleur: ctx.texture("color").map(|t| t.vue.clone()),
            emission: [e[0] * k, e[1] * k, e[2] * k],
            texture_emission: ctx.texture("emission").map(|t| t.vue.clone()),
            rugosite: p.float("roughness").clamp(0.0, 1.0),
            deplacement: p.float("displacement"),
            texture_deplacement: ctx.texture("displacement").map(|t| t.vue.clone()),
            shader: (!shader.trim().is_empty()).then_some(shader),
        };
        // Toujours une nouvelle valeur : une texture reliée a pu changer sans que les
        // paramètres changent, et le rendu doit relire ses vues.
        Ok(Resultat::Geometrie(Rc::new(entree.avec_materiau(materiau))))
    }
}

operateur!("geometry.material", PoseMateriau);

#[cfg(test)]
mod tests {
    use super::super::geometrie_commun::tests::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn le_materiau_se_pose_sans_copier_le_maillage() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let s = ajouter(&mut g, "geometry.sphere");
        let m = ajouter(&mut g, "geometry.material");
        lier(&mut g, s, m, "geometry");
        param(&mut g, m, "emission_intensity", ParamValue::Float(2.0));
        param(&mut g, m, "roughness", ParamValue::Float(0.1));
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
