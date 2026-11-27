//! `texture.retroaction` : image précédente (n-1) d'un nœud cible, sans cycle dans le graphe.
//!
//! Avec une cible située en aval (cas classique : rétroaction, transformation, composite,
//! cible = composite), le moteur évalue la rétroaction avant la cible : la texture de la
//! cible contient encore son image de la fin de l'image précédente, qu'on recopie. Sans
//! cible (ou si la cible est déjà évaluée), l'opérateur garde dans son état une copie de
//! l'image source (la cible, sinon son entrée) et la rend à l'image suivante. La première
//! image (et tant que « réinitialiser » est coché) est l'entrée.
//!
//! « Persistance (secondes) » > 0 : l'image précédente est atténuée (RVB multiplié par
//! exp(-dt / persistance)), donc une traînée dure le même temps à 30 ou à 144 i/s. À 0, aucune
//! atténuation : la persistance dépend alors des nœuds en aval et du nombre d'images.

use projekt_graph::NodeId;

use crate::{Contexte, Operateur, Params, Resultat, TextureNoeud, Uniformes, entete, operateur};

const FRAGMENT: &str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(entree, smp, in.uv, 0.0);
    return vec4<f32>(c.rgb * u.p.x, c.a);
}
"#;

#[derive(Default)]
struct Retroaction {
    /// Image précédente de la source (cible déjà évaluée, ou entrée).
    etat: Option<TextureNoeud>,
    /// L'état contient une image à rendre.
    valide: bool,
}

impl Operateur for Retroaction {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let pipeline =
            ctx.pipeline("texture.retroaction", &["entree"], || format!("{}{}", entete(&["entree"]), FRAGMENT))?;
        // Copie telle quelle (état, entrée) ; image précédente atténuée selon la durée écoulée.
        let u = Uniformes::p([1.0, 0.0, 0.0, 0.0]);
        let attenue = Uniformes::p([attenuation(ctx.params.float("persistance"), ctx.dt), 0.0, 0.0, 0.0]);
        let reinit = ctx.params.booleen("reinitialiser");
        let cible = Some(ctx.params.entier("cible")).filter(|c| *c > 0).map(|c| NodeId(c as u64));
        let entree = ctx.vue_ou_vide("entree");

        // Cible en aval : sa texture porte encore l'image n-1.
        if let Some(c) = cible.filter(|c| ctx.en_attente(*c)) {
            let precedente = if reinit { None } else { ctx.texture_precedente(c).map(|t| t.vue.clone()) };
            match &precedente {
                Some(p) => ctx.dessiner(&pipeline, &sortie.vue, &attenue, &[p]),
                None => ctx.dessiner(&pipeline, &sortie.vue, &u, &[&entree]),
            }
            return Ok(Resultat::Image);
        }

        // Sinon : état propre au nœud.
        let (l, h, f) = (sortie.largeur, sortie.hauteur, sortie.format);
        if !self.etat.as_ref().is_some_and(|t| (t.largeur, t.hauteur, t.format) == (l, h, f)) {
            self.etat = Some(ctx.creer_texture(l, h, f));
            self.valide = false;
        }
        let etat = self.etat.as_ref().expect("état de la rétroaction");
        let source = cible.and_then(|c| ctx.texture_du_noeud(c)).map_or_else(|| entree.clone(), |t| t.vue.clone());
        if self.valide && !reinit {
            ctx.dessiner(&pipeline, &sortie.vue, &attenue, &[&etat.vue]);
        } else {
            ctx.dessiner(&pipeline, &sortie.vue, &u, &[&entree]);
        }
        ctx.dessiner(&pipeline, &etat.vue, &u, &[&source]);
        self.valide = true;
        Ok(Resultat::Image)
    }
}

/// Facteur appliqué à l'image précédente : exp(-dt / persistance), 1 si la persistance est nulle
/// (comportement historique, par image) ou si le temps n'a pas avancé.
fn attenuation(persistance: f32, dt: f32) -> f32 {
    if persistance > 0.0 && dt > 0.0 { (-dt / persistance).exp() } else { 1.0 }
}

operateur!("texture.retroaction", Retroaction);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn rouge(e: &crate::Engine, n: projekt_graph::NodeId) -> u8 {
        e.read_rgba8(n).unwrap().get_pixel(10, 10).0[0]
    }

    fn couleur(g: &mut History, n: projekt_graph::NodeId, r: f32) {
        param(g, n, "couleur", ParamValue::Couleur([r, 0.0, 0.0, 1.0]));
    }

    #[test]
    fn sans_cible_l_image_n_vaut_l_entree_de_n_moins_1() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "texture.couleur");
        let r = ajouter(&mut g, "texture.retroaction");
        lier(&mut g, c, r, "entree");
        couleur(&mut g, c, 0.2);
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert!(proche(rouge(&e, r), 51), "première image : l'entrée");
        couleur(&mut g, c, 0.6);
        e.evaluate(g.graph(), 1.0, &[r]).unwrap();
        assert!(proche(rouge(&e, r), 51), "image 1 : l'entrée de l'image 0");
        couleur(&mut g, c, 1.0);
        e.evaluate(g.graph(), 2.0, &[r]).unwrap();
        assert!(proche(rouge(&e, r), 153), "image 2 : l'entrée de l'image 1");
        // Réinitialiser : retour à l'entrée courante.
        param(&mut g, r, "reinitialiser", ParamValue::Bool(true));
        e.evaluate(g.graph(), 3.0, &[r]).unwrap();
        assert!(proche(rouge(&e, r), 255));
    }

    /// Rétroaction -> composite (avec une source) -> cible : chaque image garde la moitié
    /// de la précédente, d'où des traînées qui s'estompent (1, 0.5, 0.25...).
    #[test]
    fn la_chaine_classique_produit_des_trainees() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let s = ajouter(&mut g, "texture.couleur");
        let r = ajouter(&mut g, "texture.retroaction");
        let c = ajouter(&mut g, "texture.composite");
        param(&mut g, c, "opacite", ParamValue::Float(0.5));
        lier(&mut g, s, r, "entree");
        lier(&mut g, r, c, "dessous");
        lier(&mut g, s, c, "dessus");
        param(&mut g, r, "cible", ParamValue::Int(c.0 as i32));
        couleur(&mut g, s, 1.0);
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert!(proche(rouge(&e, c), 255), "image 0");
        couleur(&mut g, s, 0.0);
        e.evaluate(g.graph(), 1.0, &[c]).unwrap();
        assert!(proche(rouge(&e, c), 128), "image 1 : traînée à moitié");
        e.evaluate(g.graph(), 2.0, &[c]).unwrap();
        assert!(proche(rouge(&e, c), 64), "image 2 : traînée au quart");
        e.evaluate(g.graph(), 3.0, &[c]).unwrap();
        assert!(proche(rouge(&e, c), 32), "image 3");
        // Réinitialiser repart de la source.
        couleur(&mut g, s, 0.0);
        param(&mut g, r, "reinitialiser", ParamValue::Bool(true));
        e.evaluate(g.graph(), 4.0, &[c]).unwrap();
        assert!(proche(rouge(&e, c), 0));
    }

    #[test]
    fn l_attenuation_ne_depend_que_de_la_duree() {
        assert_eq!(super::attenuation(0.0, 1.0 / 60.0), 1.0, "persistance nulle : par image");
        assert_eq!(super::attenuation(0.5, 0.0), 1.0, "temps figé : rien ne s'estompe");
        // Deux pas de 1/60 s valent un pas de 1/30 s.
        let a60 = super::attenuation(0.5, 1.0 / 60.0).powi(2);
        let a30 = super::attenuation(0.5, 1.0 / 30.0);
        assert!((a60 - a30).abs() < 1e-6, "{a60} != {a30}");
    }

    /// Traînée de la chaîne classique (composite « Éclaircir », opacité 1) après une demi-seconde
    /// de source noire, évaluée à `ips` images par seconde.
    fn trainee_apres_une_demi_seconde(e: &mut crate::Engine, ips: u32) -> u8 {
        let mut g = History::new(Graph::new());
        let s = ajouter(&mut g, "texture.couleur");
        let r = ajouter(&mut g, "texture.retroaction");
        let c = ajouter(&mut g, "texture.composite");
        param(&mut g, c, "mode", ParamValue::Int(7));
        lier(&mut g, s, r, "entree");
        lier(&mut g, r, c, "dessous");
        lier(&mut g, s, c, "dessus");
        param(&mut g, r, "cible", ParamValue::Int(c.0 as i32));
        param(&mut g, r, "persistance", ParamValue::Float(0.5));
        couleur(&mut g, s, 1.0);
        let t0 = 100.0;
        e.evaluate(g.graph(), t0, &[c]).unwrap();
        couleur(&mut g, s, 0.0);
        for i in 1..=ips / 2 {
            e.evaluate(g.graph(), t0 + i as f32 / ips as f32, &[c]).unwrap();
        }
        rouge(e, c)
    }

    #[test]
    fn la_persistance_donne_la_meme_trainee_a_30_et_60_images_par_seconde() {
        let Some(mut e) = moteur() else { return };
        let a30 = trainee_apres_une_demi_seconde(&mut e, 30);
        let Some(mut e) = moteur() else { return };
        let a60 = trainee_apres_une_demi_seconde(&mut e, 60);
        // exp(-0,5 / 0,5) = 0,37, soit 94 sur 255.
        assert!(a30.abs_diff(94) <= 2, "30 i/s : {a30}");
        assert!(a60.abs_diff(94) <= 2, "60 i/s : {a60}");
        assert!(a30.abs_diff(a60) <= 2, "30 i/s : {a30}, 60 i/s : {a60}");
    }

    #[test]
    fn une_cible_inconnue_se_comporte_comme_sans_cible() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "texture.couleur");
        let r = ajouter(&mut g, "texture.retroaction");
        lier(&mut g, c, r, "entree");
        param(&mut g, r, "cible", ParamValue::Int(9999));
        couleur(&mut g, c, 0.2);
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        couleur(&mut g, c, 0.6);
        e.evaluate(g.graph(), 1.0, &[r]).unwrap();
        assert!(proche(rouge(&e, r), 51));
    }
}
