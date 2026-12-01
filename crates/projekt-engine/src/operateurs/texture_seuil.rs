//! `texture.threshold` : chaque pixel prend la couleur basse ou haute selon sa luminance ou un
//! canal, avec une transition douce réglable.

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct Seuil;

impl PleinEcran for Seuil {
    const ENTREES: &'static [&'static str] = &["input"];
    // u.p = (seuil, douceur, canal, 0) ; canal : 0 luminance, 1 rouge, 2 vert, 3 bleu, 4 alpha.
    // u.q = couleur basse, u.r = couleur haute.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let e = textureSampleLevel(input, smp, in.uv, 0.0);
    let canal = i32(round(u.p.z));
    var v = dot(e.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (canal == 1) {
        v = e.r;
    } else if (canal == 2) {
        v = e.g;
    } else if (canal == 3) {
        v = e.b;
    } else if (canal == 4) {
        v = e.a;
    }
    let demi = max(u.p.y * 0.5, 0.0001);
    let k = smoothstep(u.p.x - demi, u.p.x + demi, v);
    return mix(u.q, u.r, k);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        let p = &ctx.params;
        Uniformes {
            p: [p.float("threshold"), p.float("softness"), p.entier("channel") as f32, 0.0],
            q: p.couleur("low_color"),
            r: p.couleur("high_color"),
            ..Default::default()
        }
    }
}

plein_ecran!("texture.threshold", Seuil);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn seuil_sur_un_canal_choisi() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "texture.color");
        param(&mut g, c, "color", ParamValue::Color([0.8, 0.2, 0.2, 1.0]));
        let s = ajouter(&mut g, "texture.threshold");
        lier(&mut g, c, s, "input");
        // Canal 1 = rouge (0,8 > 0,5) : couleur haute, blanche par défaut.
        param(&mut g, s, "channel", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert_eq!(e.read_rgba8(s).unwrap().get_pixel(2, 2).0, [255, 255, 255, 255]);
        // Canal 2 = vert (0,2 < 0,5) : couleur basse, noire par défaut.
        param(&mut g, s, "channel", ParamValue::Int(2));
        e.evaluate(g.graph(), 0.1, &[s]).unwrap();
        assert_eq!(e.read_rgba8(s).unwrap().get_pixel(2, 2).0, [0, 0, 0, 255]);
    }
}
