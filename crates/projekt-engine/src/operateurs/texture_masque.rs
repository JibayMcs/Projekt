//! `texture.masque` : applique une texture de masque à l'image. Le masque est pris par sa
//! luminance. Mode Alpha : la luminance règle l'opacité. Mode Multiplication : la luminance
//! multiplie les couleurs, l'opacité ne change pas. L'inversion échange le sens du masque.

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct Masque;

impl PleinEcran for Masque {
    const ENTREES: &'static [&'static str] = &["entree", "masque"];
    // u.p = (mode 0 alpha ou 1 multiplication, inverser 0 ou 1, 0, 0).
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let e = textureSampleLevel(entree, smp, in.uv, 0.0);
    let m = textureSampleLevel(masque, smp, in.uv, 0.0);
    var mv = dot(m.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (u.p.y > 0.5) {
        mv = 1.0 - mv;
    }
    if (u.p.x < 0.5) {
        return vec4<f32>(e.rgb, e.a * mv);
    }
    return vec4<f32>(e.rgb * mv, e.a);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        let p = &ctx.params;
        Uniformes::p([
            p.entier("mode") as f32,
            if p.booleen("inverser") { 1.0 } else { 0.0 },
            0.0,
            0.0,
        ])
    }
}

plein_ecran!("texture.masque", Masque);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn couleur(g: &mut History, c: [f32; 4]) -> projekt_graph::NodeId {
        let n = ajouter(g, "texture.couleur");
        param(g, n, "couleur", ParamValue::Couleur(c));
        n
    }

    #[test]
    fn masque_noir_rend_transparent_et_blanc_opaque() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let image = couleur(&mut g, [1.0, 0.0, 0.0, 1.0]);
        let noir = couleur(&mut g, [0.0, 0.0, 0.0, 1.0]);
        let blanc = couleur(&mut g, [1.0, 1.0, 1.0, 1.0]);
        let m1 = ajouter(&mut g, "texture.masque");
        lier(&mut g, image, m1, "entree");
        lier(&mut g, noir, m1, "masque");
        let m2 = ajouter(&mut g, "texture.masque");
        lier(&mut g, image, m2, "entree");
        lier(&mut g, blanc, m2, "masque");
        e.evaluate(g.graph(), 0.0, &[m1, m2]).unwrap();
        assert_eq!(e.read_rgba8(m1).unwrap().get_pixel(2, 2).0[3], 0);
        assert_eq!(e.read_rgba8(m2).unwrap().get_pixel(2, 2).0, [255, 0, 0, 255]);
    }

    #[test]
    fn multiplication_et_inversion() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let image = couleur(&mut g, [1.0, 0.0, 0.0, 1.0]);
        let gris = couleur(&mut g, [0.5, 0.5, 0.5, 1.0]);
        let m = ajouter(&mut g, "texture.masque");
        lier(&mut g, image, m, "entree");
        lier(&mut g, gris, m, "masque");
        param(&mut g, m, "mode", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.0, &[m]).unwrap();
        let p = e.read_rgba8(m).unwrap().get_pixel(2, 2).0;
        assert!(proche(p[0], 128) && p[1] == 0 && p[3] == 255, "{p:?}");
        // Inversé : le gris 0,5 devient 0,5 aussi ; le noir devient blanc (multiplication neutre).
        param(&mut g, m, "inverser", ParamValue::Bool(true));
        param(&mut g, m, "mode", ParamValue::Int(0));
        e.evaluate(g.graph(), 0.1, &[m]).unwrap();
        assert!(proche(e.read_rgba8(m).unwrap().get_pixel(2, 2).0[3], 128));
    }
}
