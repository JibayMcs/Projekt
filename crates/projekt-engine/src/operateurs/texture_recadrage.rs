//! `texture.crop` : garde la partie de l'entrée délimitée par des proportions retirées de
//! chaque bord. La résolution de sortie suit la zone recadrée (voir `NodeKindDef::avec_cadrage`).

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct Recadrage;

impl PleinEcran for Recadrage {
    const ENTREES: &'static [&'static str] = &["input"];
    // u.p = (gauche, droite, haut, bas), en proportions de l'entrée.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let largeur = max(1.0 - u.p.x - u.p.y, 0.0001);
    let hauteur = max(1.0 - u.p.z - u.p.w, 0.0001);
    let uv = vec2<f32>(u.p.x + in.uv.x * largeur, u.p.z + in.uv.y * hauteur);
    return textureSampleLevel(input, smp, uv, 0.0);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        let p = &ctx.params;
        Uniformes {
            p: [p.float("left"), p.float("right"), p.float("top"), p.float("bottom")],
            ..Default::default()
        }
    }
}

plein_ecran!("texture.crop", Recadrage);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn recadrage_moitie_gauche_donne_la_moitie_droite_de_l_entree() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let d = ajouter(&mut g, "texture.gradient");
        let r = ajouter(&mut g, "texture.crop");
        lier(&mut g, d, r, "input");
        param(&mut g, r, "left", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 0.0, &[d, r]).unwrap();
        let entree = e.read_rgba8(d).unwrap();
        let sortie = e.read_rgba8(r).unwrap();
        // La résolution suit la zone recadrée : moitié de la largeur de l'entrée.
        assert_eq!(sortie.dimensions(), (32, 36));
        for (x, y, p) in sortie.enumerate_pixels() {
            let q = entree.get_pixel(x + 32, y).0;
            for k in 0..3 {
                assert!(proche(p.0[k], q[k]), "pixel ({x}, {y}) : {:?} attendu {:?}", p.0, q);
            }
        }
    }
}
