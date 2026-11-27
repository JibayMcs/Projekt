//! `texture.incrustation_luminance` : luma key. Les pixels plus sombres que `bas` et plus clairs
//! que `haut` deviennent transparents, avec une transition de largeur `douceur`.

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct IncrustationLuminance;

impl PleinEcran for IncrustationLuminance {
    const ENTREES: &'static [&'static str] = &["entree"];
    // u.p = (bas, haut, douceur, inverser 0 ou 1).
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let e = textureSampleLevel(entree, smp, in.uv, 0.0);
    let l = dot(e.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let d = max(u.p.z, 0.0001);
    // Rien ne s'éteint en dessous de bas ni au-dessus de haut ; la transition est à l'extérieur.
    let garde_bas = smoothstep(u.p.x - d, u.p.x, l);
    let garde_haut = 1.0 - smoothstep(u.p.y, u.p.y + d, l);
    var a = garde_bas * garde_haut;
    if (u.p.w > 0.5) {
        a = 1.0 - a;
    }
    return vec4<f32>(e.rgb, e.a * a);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        let p = &ctx.params;
        Uniformes::p([
            p.float("bas"),
            p.float("haut"),
            p.float("douceur"),
            if p.booleen("inverser") { 1.0 } else { 0.0 },
        ])
    }
}

plein_ecran!("texture.incrustation_luminance", IncrustationLuminance);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn image(g: &mut History, gris: f32) -> projekt_graph::NodeId {
        let c = ajouter(g, "texture.couleur");
        param(g, c, "couleur", ParamValue::Couleur([gris, gris, gris, 1.0]));
        c
    }

    #[test]
    fn luminance_entre_les_bornes_reste_opaque() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = image(&mut g, 0.5);
        let k = ajouter(&mut g, "texture.incrustation_luminance");
        lier(&mut g, c, k, "entree");
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        assert_eq!(e.read_rgba8(k).unwrap().get_pixel(2, 2).0[3], 255);
    }

    #[test]
    fn noir_sous_le_bas_et_blanc_au_dessus_du_haut_sont_transparents() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let noir = image(&mut g, 0.0);
        let blanc = image(&mut g, 1.0);
        let kn = ajouter(&mut g, "texture.incrustation_luminance");
        lier(&mut g, noir, kn, "entree");
        let kb = ajouter(&mut g, "texture.incrustation_luminance");
        lier(&mut g, blanc, kb, "entree");
        param(&mut g, kb, "haut", ParamValue::Float(0.9));
        e.evaluate(g.graph(), 0.0, &[kn, kb]).unwrap();
        assert_eq!(e.read_rgba8(kn).unwrap().get_pixel(2, 2).0[3], 0);
        assert_eq!(e.read_rgba8(kb).unwrap().get_pixel(2, 2).0[3], 0);
    }

    #[test]
    fn inverser_echange_la_selection() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = image(&mut g, 0.5);
        let k = ajouter(&mut g, "texture.incrustation_luminance");
        lier(&mut g, c, k, "entree");
        param(&mut g, k, "inverser", ParamValue::Bool(true));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        assert_eq!(e.read_rgba8(k).unwrap().get_pixel(2, 2).0[3], 0);
    }
}
