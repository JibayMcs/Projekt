//! `texture.composite` : fusion du dessus sur le dessous (9 modes) avec opacité du dessus.

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct Composite;

impl PleinEcran for Composite {
    const ENTREES: &'static [&'static str] = &["dessous", "dessus"];
    // u.p.x = mode, u.p.y = opacité du dessus
    const FRAGMENT: &'static str = r#"
fn fusion(mode: i32, b: vec3<f32>, s: vec3<f32>) -> vec3<f32> {
    switch mode {
        case 1: { return b + s; }
        case 2: { return max(b - s, vec3<f32>(0.0)); }
        case 3: { return b * s; }
        case 4: { return b + s - b * s; }
        case 5: {
            let sombre = 2.0 * b * s;
            let clair = vec3<f32>(1.0) - 2.0 * (vec3<f32>(1.0) - b) * (vec3<f32>(1.0) - s);
            return select(clair, sombre, b < vec3<f32>(0.5));
        }
        case 6: { return abs(b - s); }
        case 7: { return max(b, s); }
        case 8: { return min(b, s); }
        default: { return s; }
    }
}

@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let cb = textureSampleLevel(dessous, smp, in.uv, 0.0);
    let cs = textureSampleLevel(dessus, smp, in.uv, 0.0);
    let ab = cb.a;
    let as_ = cs.a * clamp(u.p.y, 0.0, 1.0);
    let ao = as_ + ab * (1.0 - as_);
    let f = fusion(i32(u.p.x), cb.rgb, cs.rgb);
    let num = (1.0 - as_) * ab * cb.rgb + as_ * ((1.0 - ab) * cs.rgb + ab * f);
    return vec4<f32>(num / max(ao, 1e-6), ao);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        Uniformes::p([ctx.params.entier("mode") as f32, ctx.params.float("opacite"), 0.0, 0.0])
    }
}

plein_ecran!("texture.composite", Composite);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    const DESSOUS: [f32; 3] = [0.8, 0.4, 0.2];
    const DESSUS: [f32; 3] = [0.5, 0.6, 0.1];

    fn reference(mode: i32, b: f32, s: f32) -> f32 {
        match mode {
            0 => s,
            1 => b + s,
            2 => (b - s).max(0.0),
            3 => b * s,
            4 => b + s - b * s,
            5 => {
                if b < 0.5 {
                    2.0 * b * s
                } else {
                    1.0 - 2.0 * (1.0 - b) * (1.0 - s)
                }
            }
            6 => (b - s).abs(),
            7 => b.max(s),
            _ => b.min(s),
        }
    }

    fn octet(v: f32) -> u8 {
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    }

    #[test]
    fn chaque_mode_donne_la_couleur_attendue() {
        let Some(mut e) = moteur() else { return };
        for mode in 0..9 {
            let mut g = History::new(Graph::new());
            let b = ajouter(&mut g, "texture.couleur");
            let s = ajouter(&mut g, "texture.couleur");
            param(&mut g, b, "couleur", ParamValue::Couleur([DESSOUS[0], DESSOUS[1], DESSOUS[2], 1.0]));
            param(&mut g, s, "couleur", ParamValue::Couleur([DESSUS[0], DESSUS[1], DESSUS[2], 1.0]));
            let c = ajouter(&mut g, "texture.composite");
            param(&mut g, c, "mode", ParamValue::Int(mode));
            lier(&mut g, b, c, "dessous");
            lier(&mut g, s, c, "dessus");
            e.evaluate(g.graph(), 0.0, &[c]).unwrap();
            assert_eq!(e.erreur(c), None);
            let img = e.read_rgba8(c).unwrap();
            for p in img.pixels() {
                for k in 0..3 {
                    let attendu = octet(reference(mode, DESSOUS[k], DESSUS[k]));
                    assert!(proche(p.0[k], attendu), "mode {mode} canal {k} : {} au lieu de {attendu}", p.0[k]);
                }
                assert_eq!(p.0[3], 255);
            }
        }
    }

    #[test]
    fn l_opacite_melange_le_dessus() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let b = ajouter(&mut g, "texture.couleur");
        let s = ajouter(&mut g, "texture.couleur");
        param(&mut g, b, "couleur", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]));
        param(&mut g, s, "couleur", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0]));
        let c = ajouter(&mut g, "texture.composite");
        param(&mut g, c, "opacite", ParamValue::Float(0.25));
        lier(&mut g, b, c, "dessous");
        lier(&mut g, s, c, "dessus");
        e.evaluate(g.graph(), 0.0, &[c]).unwrap();
        let img = e.read_rgba8(c).unwrap();
        for p in img.pixels() {
            assert!(proche(p.0[0], 64) && p.0[3] == 255, "{:?}", p.0);
        }
    }
}
