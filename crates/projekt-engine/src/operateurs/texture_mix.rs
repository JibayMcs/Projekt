//! `texture.mix` : mélange linéaire de `a` et `b` (opérateur plein écran).

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct Mix;

impl PleinEcran for Mix {
    const ENTREES: &'static [&'static str] = &["a", "b"];
    // u.p.x = facteur
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let ca = textureSampleLevel(a, smp, in.uv, 0.0);
    let cb = textureSampleLevel(b, smp, in.uv, 0.0);
    return mix(ca, cb, u.p.x);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        Uniformes::p([ctx.params.float("facteur"), 0.0, 0.0, 0.0])
    }
}

plein_ecran!("texture.mix", Mix);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn mix_a_un_demi() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let a = ajouter(&mut g, "texture.couleur");
        let b = ajouter(&mut g, "texture.couleur");
        param(&mut g, a, "couleur", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
        param(&mut g, b, "couleur", ParamValue::Couleur([0.0, 0.0, 1.0, 1.0]));
        let m = ajouter(&mut g, "texture.mix");
        lier(&mut g, a, m, "a");
        lier(&mut g, b, m, "b");
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        let img = e.read_rgba8(m).unwrap();
        for p in img.pixels() {
            assert!(proche(p.0[0], 128) && p.0[1] == 0 && proche(p.0[2], 128) && p.0[3] == 255, "{:?}", p.0);
        }
    }
}
