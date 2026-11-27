//! `texture.flou` : flou gaussien séparable en deux passes (horizontale puis verticale),
//! ou flou directionnel en une passe le long d'un angle.

use crate::{Contexte, Operateur, Params, Resultat, TextureNoeud, Uniformes, entete, operateur};

// u.p.xy = pas d'un échantillon en coordonnées uv, u.p.z = nombre d'échantillons de chaque
// côté. Les poids sont gaussiens (écart type = un tiers du rayon) ; la moyenne est pondérée
// par l'alpha pour que les zones transparentes ne noircissent pas les bords.
const FRAGMENT: &str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let n = max(i32(u.p.z), 1);
    var rgb = vec3<f32>(0.0);
    var alpha = 0.0;
    var poids = 0.0;
    for (var i = -n; i <= n; i++) {
        let t = f32(i) / f32(n);
        let w = exp(-4.5 * t * t);
        let c = textureSampleLevel(entree, smp, in.uv + f32(i) * u.p.xy, 0.0);
        rgb += w * c.rgb * c.a;
        alpha += w * c.a;
        poids += w;
    }
    return vec4<f32>(rgb / max(alpha, 1e-6), alpha / poids);
}
"#;

/// Échantillons de chaque côté du centre, selon la qualité.
const ECHANTILLONS: [i32; 4] = [4, 8, 16, 32];

#[derive(Default)]
struct Flou {
    /// Résultat de la première passe, gardé d'une image à l'autre.
    travail: Option<TextureNoeud>,
}

fn pas(rayon: f32, n: i32, dir: [f32; 2], largeur: u32, hauteur: u32) -> [f32; 4] {
    let pixels = rayon / n as f32;
    [pixels * dir[0] / largeur as f32, pixels * dir[1] / hauteur as f32, n as f32, 0.0]
}

impl Operateur for Flou {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        false
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let pipeline = ctx.pipeline("texture.flou", &["entree"], || format!("{}{}", entete(&["entree"]), FRAGMENT))?;
        let rayon = ctx.params.float("rayon").max(0.0);
        let n = ECHANTILLONS[ctx.params.entier("qualite").clamp(0, 3) as usize];
        let entree = ctx.vue_ou_vide("entree");
        let (l, h) = (sortie.largeur, sortie.hauteur);
        if ctx.params.booleen("directionnel") {
            let a = ctx.params.float("angle").to_radians();
            let u = Uniformes::p(pas(rayon, n, [a.cos(), -a.sin()], l, h));
            ctx.dessiner(&pipeline, &sortie.vue, &u, &[&entree]);
            return Ok(Resultat::Image);
        }
        let meme = |t: &TextureNoeud| (t.largeur, t.hauteur, t.format) == (l, h, sortie.format);
        if !self.travail.as_ref().is_some_and(meme) {
            self.travail = Some(ctx.creer_texture(l, h, sortie.format));
        }
        let travail = self.travail.as_ref().expect("texture de travail");
        ctx.dessiner(&pipeline, &travail.vue, &Uniformes::p(pas(rayon, n, [1.0, 0.0], l, h)), &[&entree]);
        ctx.dessiner(&pipeline, &sortie.vue, &Uniformes::p(pas(rayon, n, [0.0, 1.0], l, h)), &[&travail.vue]);
        Ok(Resultat::Image)
    }
}

operateur!("texture.flou", Flou);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    /// Petit carré blanc de 2x2 pixels au centre d'une image 64x36, sur fond noir.
    fn point(g: &mut History) -> NodeId {
        let s = ajouter(g, "texture.shader");
        param(
            g,
            s,
            "code",
            ParamValue::Texte(
                "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { let d = abs(uv - vec2<f32>(0.5)); \
                 let v = select(0.0, 1.0, d.x < 1.0 / 64.0 && d.y < 1.0 / 36.0); return vec4<f32>(v, v, v, 1.0); }"
                    .into(),
            ),
        );
        s
    }

    fn rouge(img: &image::RgbaImage, x: u32, y: u32) -> u8 {
        img.get_pixel(x, y).0[0]
    }

    #[test]
    fn un_point_s_etale_dans_les_deux_directions() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let p = point(&mut g);
        let f = ajouter(&mut g, "texture.flou");
        param(&mut g, f, "rayon", ParamValue::Float(6.0));
        lier(&mut g, p, f, "entree");
        e.evaluate(g.graph(), 0.0, &[p, f]).unwrap();
        assert_eq!(e.erreur(f), None);
        let net = e.read_rgba8(p).unwrap();
        assert_eq!(rouge(&net, 31, 17), 255);
        assert_eq!(rouge(&net, 28, 17), 0);
        let flou = e.read_rgba8(f).unwrap();
        assert!(rouge(&flou, 31, 17) < 255 && rouge(&flou, 31, 17) > 0, "le centre doit s'atténuer");
        assert!(rouge(&flou, 28, 17) > 0, "étalement horizontal");
        assert!(rouge(&flou, 31, 14) > 0, "étalement vertical");
        assert!(rouge(&flou, 34, 20) > 0, "étalement diagonal (deux passes)");
        assert_eq!(rouge(&flou, 0, 0), 0, "loin du point, rien");
        // Plus on s'éloigne, moins il y a de lumière.
        assert!(rouge(&flou, 29, 17) >= rouge(&flou, 27, 17));
    }

    #[test]
    fn un_rayon_nul_ne_change_rien() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let p = point(&mut g);
        let f = ajouter(&mut g, "texture.flou");
        param(&mut g, f, "rayon", ParamValue::Float(0.0));
        lier(&mut g, p, f, "entree");
        e.evaluate(g.graph(), 0.0, &[p, f]).unwrap();
        assert_eq!(e.read_rgba8(p).unwrap(), e.read_rgba8(f).unwrap());
    }

    #[test]
    fn le_flou_directionnel_suit_l_angle() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let p = point(&mut g);
        let f = ajouter(&mut g, "texture.flou");
        param(&mut g, f, "rayon", ParamValue::Float(6.0));
        param(&mut g, f, "directionnel", ParamValue::Bool(true));
        lier(&mut g, p, f, "entree");
        e.evaluate(g.graph(), 0.0, &[f]).unwrap();
        let h = e.read_rgba8(f).unwrap();
        assert!(rouge(&h, 28, 17) > 0 && rouge(&h, 31, 14) == 0, "angle 0 : horizontal seulement");
        param(&mut g, f, "angle", ParamValue::Float(90.0));
        e.evaluate(g.graph(), 0.0, &[f]).unwrap();
        let v = e.read_rgba8(f).unwrap();
        assert!(rouge(&v, 31, 14) > 0 && rouge(&v, 28, 17) == 0, "angle 90 : vertical seulement");
    }
}
