//! `texture.contours` : bords Sobel de la luminance, ou lignes de niveau (isolignes de la
//! luminance, en nombre réglable, qui peuvent défiler). Les traits sont dessinés en `couleur`
//! sur `fond`. Les deux modes sont calculés dans le même fragment : pas de branche sur les
//! dérivées (`fwidth`), donc pas de contrainte de flot de contrôle uniforme.

use crate::{Contexte, Params, PleinEcran, Uniformes, plein_ecran};

struct Contours;

impl PleinEcran for Contours {
    const ENTREES: &'static [&'static str] = &["entree"];
    // u.p = (épaisseur en pixels, seuil des bords, mode 0 bords ou 1 lignes, nombre de niveaux),
    // u.q = couleur des traits, u.r = couleur de fond, u.s.x = défilement (niveaux par seconde),
    // u.globales.x = temps, u.globales.y/z = taille de l'image.
    const FRAGMENT: &'static str = r#"
fn luma(uv: vec2<f32>) -> f32 {
    let c = textureSampleLevel(entree, smp, uv, 0.0);
    return dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let pas = u.p.x / vec2<f32>(u.globales.y, u.globales.z);
    let dx = vec2<f32>(pas.x, 0.0);
    let dy = vec2<f32>(0.0, pas.y);
    // Sobel sur la luminance, à une distance de u.p.x pixels.
    let hg = luma(in.uv - dx - dy);
    let h = luma(in.uv - dy);
    let hd = luma(in.uv + dx - dy);
    let g = luma(in.uv - dx);
    let d = luma(in.uv + dx);
    let bg = luma(in.uv - dx + dy);
    let b = luma(in.uv + dy);
    let bd = luma(in.uv + dx + dy);
    let gx = (hd + 2.0 * d + bd) - (hg + 2.0 * g + bg);
    let gy = (bg + 2.0 * b + bd) - (hg + 2.0 * h + hd);
    let force = length(vec2<f32>(gx, gy)) * 0.25;
    let bords = smoothstep(u.p.y, u.p.y + 0.02, force);

    // Lignes de niveau : la luminance, multipliée par le nombre de niveaux et décalée dans le
    // temps, est lue modulo 1 ; une ligne est là où la valeur passe près d'un entier.
    let l = luma(in.uv);
    let niveau = l * u.p.w + u.s.x * u.globales.x;
    let t = fract(niveau);
    let distance_niveau = min(t, 1.0 - t);
    let fw = fwidth(niveau);
    // Demi-épaisseur en niveaux : u.p.x pixels de large au total.
    let demi = max(fw * u.p.x * 0.5, 0.00001);
    let lignes = (1.0 - smoothstep(0.0, demi, distance_niveau)) * step(0.00001, fw);

    let marque = mix(bords, lignes, step(0.5, u.p.z));
    return mix(u.r, u.q, clamp(marque, 0.0, 1.0));
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        let p = &ctx.params;
        Uniformes {
            p: [
                p.float("epaisseur"),
                p.float("seuil"),
                p.entier("mode") as f32,
                p.entier("niveaux") as f32,
            ],
            q: p.couleur("couleur"),
            r: p.couleur("fond"),
            s: [p.float("defilement"), 0.0, 0.0, 0.0],
            ..Default::default()
        }
    }

    fn temporel(params: &Params<'_>) -> bool {
        params.entier("mode") == 1 && params.float("defilement") != 0.0
    }
}

plein_ecran!("texture.contours", Contours);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    /// Dégradé horizontal noir -> blanc, seuillé au milieu : un bord vertical net au centre.
    fn bord_vertical(g: &mut History) -> projekt_graph::NodeId {
        let d = ajouter(g, "texture.degrade");
        param(g, d, "forme", ParamValue::Int(0));
        param(g, d, "repetition", ParamValue::Int(1));
        param(g, d, "angle", ParamValue::Float(0.0));
        let s = ajouter(g, "texture.seuil");
        lier(g, d, s, "entree");
        param(g, s, "seuil", ParamValue::Float(0.5));
        param(g, s, "douceur", ParamValue::Float(0.0));
        s
    }

    #[test]
    fn bord_detecte_et_fond_ailleurs() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let src = bord_vertical(&mut g);
        let c = ajouter(&mut g, "texture.contours");
        lier(&mut g, src, c, "entree");
        param(&mut g, c, "couleur", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
        param(&mut g, c, "fond", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert!(e.erreur(c).is_none(), "{:?}", e.erreur(c));
        let img = e.read_rgba8(c).unwrap();
        // Loin du bord : fond noir.
        assert_eq!(img.get_pixel(2, 18).0, [0, 0, 0, 255]);
        // Près du bord central : trait rouge.
        assert!((30..=34).any(|x| img.get_pixel(x, 18).0 == [255, 0, 0, 255]), "bord absent");
    }

    #[test]
    fn lignes_de_niveau_couvrent_une_partie_de_l_image() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let d = ajouter(&mut g, "texture.degrade");
        param(&mut g, d, "forme", ParamValue::Int(0));
        param(&mut g, d, "repetition", ParamValue::Int(1));
        param(&mut g, d, "angle", ParamValue::Float(0.0));
        let c = ajouter(&mut g, "texture.contours");
        lier(&mut g, d, c, "entree");
        param(&mut g, c, "mode", ParamValue::Int(1));
        param(&mut g, c, "niveaux", ParamValue::Int(4));
        param(&mut g, c, "couleur", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
        param(&mut g, c, "fond", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        assert!(e.erreur(c).is_none(), "{:?}", e.erreur(c));
        let img = e.read_rgba8(c).unwrap();
        let traits = img.pixels().filter(|p| p.0[0] > 200).count();
        assert!(traits > 0, "aucune ligne de niveau");
        assert!(traits < img.pixels().count() / 2, "trop de traits : {traits}");
    }
}
