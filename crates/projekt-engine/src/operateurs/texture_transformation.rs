//! `texture.transformation` : position, échelle (uniforme et par axe), rotation autour d'un
//! pivot, et traitement des bords (transparent, répéter, miroir, étirer).

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct Transformation;

impl PleinEcran for Transformation {
    const ENTREES: &'static [&'static str] = &["entree"];
    // u.p = (cos, sin, échelle X, échelle Y) de la rotation, u.q.x = mode de bord,
    // u.r = (pivot.x, pivot.y, position.x, position.y) en fractions de l'image.
    const FRAGMENT: &'static str = r#"
fn miroir(x: f32) -> f32 {
    let m = x - 2.0 * floor(x * 0.5);
    return 1.0 - abs(1.0 - m);
}

@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    // Calcul dans des unités de hauteur d'image (x corrigé de l'aspect) : rotation sans déformation.
    let aspect = u.globales.y / u.globales.z;
    let pivot = vec2<f32>(u.r.x * aspect, u.r.y);
    let pos = vec2<f32>(u.r.z * aspect, u.r.w);
    let c = vec2<f32>(in.uv.x * aspect, in.uv.y);
    // Inverse de : sortie = pivot + position + R(rotation) * S(échelle) * (entrée - pivot).
    let d = c - pivot - pos;
    let cs = u.p.x;
    let sn = u.p.y;
    let r = vec2<f32>(cs * d.x + sn * d.y, -sn * d.x + cs * d.y);
    let e = r / vec2<f32>(max(u.p.z, 0.000001), max(u.p.w, 0.000001));
    var uv = vec2<f32>(u.r.x + e.x / aspect, pivot.y + e.y);
    let mode = i32(round(u.q.x));
    if (mode == 0 && (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0)) {
        return vec4<f32>(0.0);
    }
    if (mode == 1) {
        uv = fract(uv);
    } else if (mode == 2) {
        uv = vec2<f32>(miroir(uv.x), miroir(uv.y));
    } else if (mode == 3) {
        uv = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0));
    }
    return textureSampleLevel(entree, smp, uv, 0.0);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        let p = &ctx.params;
        let angle = p.float("rotation").to_radians();
        let e = p.float("echelle");
        let pivot = p.vec2("pivot");
        let pos = p.vec2("position");
        Uniformes {
            p: [angle.cos(), angle.sin(), e * p.float("echelle_x"), e * p.float("echelle_y")],
            q: [p.entier("bord") as f32, 0.0, 0.0, 0.0],
            r: [pivot[0], pivot[1], pos[0], pos[1]],
            ..Default::default()
        }
    }
}

plein_ecran!("texture.transformation", Transformation);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn translation_laisse_le_bord_transparent() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "texture.couleur");
        param(&mut g, c, "couleur", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
        let t = ajouter(&mut g, "texture.transformation");
        lier(&mut g, c, t, "entree");
        param(&mut g, t, "position", ParamValue::Vec2([0.5, 0.0]));
        e.evaluate(g.graph(), 0.0, &[t]).unwrap();
        let img = e.read_rgba8(t).unwrap();
        // Une demi-largeur décalée : la moitié gauche est vide, la moitié droite est rouge.
        for x in 0..32 {
            assert_eq!(img.get_pixel(x, 18).0[3], 0, "colonne {x} non transparente");
        }
        for x in 32..64 {
            assert_eq!(img.get_pixel(x, 18).0, [255, 0, 0, 255], "colonne {x}");
        }
    }
}
