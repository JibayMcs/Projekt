//! `texture.degrade` : dégradé linéaire, radial ou angulaire entre deux couleurs
//! (opérateur plein écran, sans entrée).

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct Degrade;

impl PleinEcran for Degrade {
    // u.p = (forme, répétitions, angle en radians, milieu) ; u.q.xy = centre ;
    // u.r = couleur A ; u.s = couleur B. Les coordonnées sont corrigées du rapport d'aspect
    // (u.globales.y / u.globales.z) pour que le radial soit rond.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let aspect = u.globales.y / u.globales.z;
    // Demi-diagonale de l'image, en hauteurs d'image : ramène les distances dans [0, 1].
    let demi = 0.5 * sqrt(aspect * aspect + 1.0);
    let p = vec2<f32>(in.uv.x * aspect, in.uv.y) - vec2<f32>(u.q.x * aspect, u.q.y);
    let rep = u.p.y;
    var t = 0.5;
    let forme = i32(round(u.p.x));
    if (forme == 1) {
        t = length(p) / demi * rep;
    } else if (forme == 2) {
        t = (atan2(p.y, p.x) - u.p.z) / 6.283185307 * rep + 0.5;
    } else {
        let dir = vec2<f32>(cos(u.p.z), sin(u.p.z));
        t = dot(p, dir) / (2.0 * demi) * rep + 0.5;
    }
    // Position du milieu : la couleur B est atteinte en 1 et le milieu (0,5) tombe en u.p.w.
    let f = fract(t);
    let m = clamp(u.p.w, 0.01, 0.99);
    let k = select(0.5 + 0.5 * (f - m) / (1.0 - m), 0.5 * f / m, f < m);
    return mix(u.r, u.s, k);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        let p = &ctx.params;
        let c = p.vec2("centre");
        Uniformes {
            p: [p.entier("forme") as f32, p.entier("repetition") as f32, p.float("angle").to_radians(), p.float("milieu")],
            q: [c[0], c[1], 0.0, 0.0],
            r: p.couleur("couleur_a"),
            s: p.couleur("couleur_b"),
            ..Default::default()
        }
    }
}

plein_ecran!("texture.degrade", Degrade);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn degrade_lineaire_de_rouge_a_bleu() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let d = ajouter(&mut g, "texture.degrade");
        param(&mut g, d, "couleur_a", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
        param(&mut g, d, "couleur_b", ParamValue::Couleur([0.0, 0.0, 1.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[d]).unwrap();
        let img = e.read_rgba8(d).unwrap();
        let gauche = img.get_pixel(0, 18).0;
        let droite = img.get_pixel(63, 18).0;
        let milieu = img.get_pixel(31, 18).0;
        assert!(gauche[0] > 200 && gauche[2] < 60, "bord gauche : {gauche:?}");
        assert!(droite[0] < 60 && droite[2] > 200, "bord droit : {droite:?}");
        assert!(milieu[0].abs_diff(128) <= 4 && milieu[2].abs_diff(128) <= 4, "milieu : {milieu:?}");
        assert_eq!(milieu[3], 255);
    }
}
