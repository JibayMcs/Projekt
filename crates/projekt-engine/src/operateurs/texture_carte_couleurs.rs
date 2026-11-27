//! `texture.carte_couleurs` : gradient de 2 à 5 couleurs sur la luminance. Les couleurs forment
//! un anneau (la dernière revient à la première) : un décalage animé fait défiler les bandes
//! sans couture. La postérisation réduit la luminance à N niveaux avant la lecture du gradient.
//!
//! Opérateur écrit à la main (et non `PleinEcran`) : les 5 couleurs ne tiennent pas dans les
//! vec4 libres d'un `Uniformes` standard. `globales` porte donc la 5e couleur, et le temps est
//! déjà intégré dans la phase calculée sur le CPU.

use crate::{Contexte, Operateur, Params, Resultat, Uniformes, entete, operateur};

const FRAGMENT: &str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    // u.p = (phase, postérisation, nombre de couleurs, 0), u.q, u.r, u.s, u.t, u.globales = couleurs 1 à 5.
    let e = textureSampleLevel(entree, smp, in.uv, 0.0);
    var l = dot(e.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let n = u.p.y;
    if (n >= 2.0) {
        l = floor(clamp(l, 0.0, 0.99999) * n) / (n - 1.0);
    }
    let nb = u.p.z;
    let x = l * (nb - 1.0) / nb + u.p.x;
    let rho = fract(x) * nb;
    let k = min(i32(floor(rho)), i32(nb) - 1);
    let f = rho - floor(rho);
    var cs = array<vec4<f32>, 5>(u.q, u.r, u.s, u.t, u.globales);
    let c = mix(cs[k], cs[(k + 1) % i32(nb)], f);
    return vec4<f32>(c.rgb, c.a * e.a);
}
"#;

#[derive(Default)]
struct CarteCouleurs;

impl Operateur for CarteCouleurs {
    fn temporel(&self, params: &Params<'_>) -> bool {
        params.float("vitesse") != 0.0
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let pipeline = ctx.pipeline("texture.carte_couleurs", &["entree"], || format!("{}{}", entete(&["entree"]), FRAGMENT))?;
        let (phase, poster, nombre, c) = {
            let p = &ctx.params;
            (
                p.float("decalage") + ctx.temps * p.float("vitesse"),
                p.entier("posterisation").max(0) as f32,
                p.entier("nombre").clamp(2, 5) as f32,
                [p.couleur("couleur_1"), p.couleur("couleur_2"), p.couleur("couleur_3"), p.couleur("couleur_4"), p.couleur("couleur_5")],
            )
        };
        let u = Uniformes {
            p: [phase.rem_euclid(1.0), poster, nombre, 0.0],
            q: c[0],
            r: c[1],
            s: c[2],
            t: c[3],
            globales: c[4],
        };
        let entree = ctx.vue_ou_vide("entree");
        ctx.dessiner(&pipeline, &sortie.vue, &u, &[&entree]);
        Ok(Resultat::Image)
    }
}

operateur!("texture.carte_couleurs", CarteCouleurs);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn gris(g: &mut History, v: f32) -> projekt_graph::NodeId {
        let c = ajouter(g, "texture.couleur");
        param(g, c, "couleur", ParamValue::Couleur([v, v, v, 1.0]));
        c
    }

    /// Deux couleurs : rouge puis bleu.
    fn deux_couleurs(g: &mut History, k: projekt_graph::NodeId) {
        param(g, k, "nombre", ParamValue::Int(2));
        param(g, k, "couleur_1", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
        param(g, k, "couleur_2", ParamValue::Couleur([0.0, 0.0, 1.0, 1.0]));
    }

    #[test]
    fn gradient_sur_la_luminance() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let noir = gris(&mut g, 0.0);
        let blanc = gris(&mut g, 1.0);
        let milieu = gris(&mut g, 0.25);
        let k1 = ajouter(&mut g, "texture.carte_couleurs");
        let k2 = ajouter(&mut g, "texture.carte_couleurs");
        let k3 = ajouter(&mut g, "texture.carte_couleurs");
        for (k, s) in [(k1, noir), (k2, blanc), (k3, milieu)] {
            lier(&mut g, s, k, "entree");
            deux_couleurs(&mut g, k);
        }
        e.evaluate(g.graph(), 0.0, &[k1, k2, k3]).unwrap();
        // Noir -> couleur 1, blanc -> couleur 2 (la dernière de l'anneau atteinte à 1).
        assert!(proche(e.read_rgba8(k1).unwrap().get_pixel(2, 2).0[0], 255));
        assert!(proche(e.read_rgba8(k2).unwrap().get_pixel(2, 2).0[2], 255));
        // Luminance 0,25 : 1/4 du chemin de rouge vers bleu, soit (0,75 ; 0 ; 0,25).
        let m = e.read_rgba8(k3).unwrap().get_pixel(2, 2).0;
        assert!(proche(m[0], 191) && m[1] == 0 && proche(m[2], 64), "{m:?}");
    }

    #[test]
    fn posterisation_en_deux_niveaux() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = gris(&mut g, 0.3);
        let d = gris(&mut g, 0.7);
        let k1 = ajouter(&mut g, "texture.carte_couleurs");
        let k2 = ajouter(&mut g, "texture.carte_couleurs");
        for (k, s) in [(k1, c), (k2, d)] {
            lier(&mut g, s, k, "entree");
            deux_couleurs(&mut g, k);
            param(&mut g, k, "posterisation", ParamValue::Int(2));
        }
        e.evaluate(g.graph(), 0.0, &[k1, k2]).unwrap();
        // 0,3 tombe au niveau bas (rouge), 0,7 au niveau haut (bleu).
        assert_eq!(e.read_rgba8(k1).unwrap().get_pixel(2, 2).0, [255, 0, 0, 255]);
        assert_eq!(e.read_rgba8(k2).unwrap().get_pixel(2, 2).0, [0, 0, 255, 255]);
    }

    #[test]
    fn decalage_anime_change_l_image() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let s = gris(&mut g, 0.25);
        let k = ajouter(&mut g, "texture.carte_couleurs");
        lier(&mut g, s, k, "entree");
        deux_couleurs(&mut g, k);
        param(&mut g, k, "vitesse", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let avant = e.read_rgba8(k).unwrap().get_pixel(2, 2).0;
        e.evaluate(g.graph(), 0.25, &[k]).unwrap();
        let apres = e.read_rgba8(k).unwrap().get_pixel(2, 2).0;
        assert_ne!(avant, apres, "le décalage doit faire défiler la carte");
    }
}
