//! `texture.decalage_chromatique` : aberration chromatique. Le rouge et le bleu sont décalés en
//! sens contraire de part et d'autre du vert : radialement (depuis le centre de l'image) ou
//! selon un angle. Le décalage est une fraction de l'image (coordonnées UV).

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct DecalageChromatique;

impl PleinEcran for DecalageChromatique {
    const ENTREES: &'static [&'static str] = &["entree"];
    // u.p = (intensité, mode 0 radial ou 1 directionnel, angle en radians, 0).
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    var d = vec2<f32>(0.0);
    if (u.p.y < 0.5) {
        d = (in.uv - vec2<f32>(0.5)) * u.p.x;
    } else {
        d = vec2<f32>(cos(u.p.z), sin(u.p.z)) * u.p.x;
    }
    let r = textureSampleLevel(entree, smp, in.uv + d, 0.0);
    let v = textureSampleLevel(entree, smp, in.uv, 0.0);
    let b = textureSampleLevel(entree, smp, in.uv - d, 0.0);
    return vec4<f32>(r.r, v.g, b.b, v.a);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        let p = &ctx.params;
        Uniformes::p([
            p.float("intensite"),
            p.entier("mode") as f32,
            p.float("angle").to_radians(),
            0.0,
        ])
    }
}

plein_ecran!("texture.decalage_chromatique", DecalageChromatique);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    /// Dégradé horizontal noir -> blanc : la luminance croît de gauche à droite.
    fn degrade(g: &mut History) -> projekt_graph::NodeId {
        let d = ajouter(g, "texture.degrade");
        param(g, d, "forme", ParamValue::Int(0));
        param(g, d, "repetition", ParamValue::Int(1));
        param(g, d, "angle", ParamValue::Float(0.0));
        d
    }

    #[test]
    fn directionnel_separe_rouge_et_bleu() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let d = degrade(&mut g);
        let k = ajouter(&mut g, "texture.decalage_chromatique");
        lier(&mut g, d, k, "entree");
        param(&mut g, k, "mode", ParamValue::Int(1));
        param(&mut g, k, "intensite", ParamValue::Float(0.1));
        param(&mut g, k, "angle", ParamValue::Float(0.0));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        // Le rouge est lu à droite (plus clair), le bleu à gauche (plus sombre).
        let p = e.read_rgba8(k).unwrap().get_pixel(32, 18).0;
        assert!(p[0] as i32 - p[2] as i32 > 20, "rouge et bleu non séparés : {p:?}");
    }

    #[test]
    fn radial_laisse_une_couleur_uniforme_inchangee() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "texture.couleur");
        param(&mut g, c, "couleur", ParamValue::Couleur([0.4, 0.6, 0.2, 1.0]));
        let k = ajouter(&mut g, "texture.decalage_chromatique");
        lier(&mut g, c, k, "entree");
        param(&mut g, k, "intensite", ParamValue::Float(0.1));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let img = e.read_rgba8(k).unwrap();
        assert!(img.pixels().all(|p| proche(p.0[0], 102) && proche(p.0[1], 153) && proche(p.0[2], 51)));
    }
}
