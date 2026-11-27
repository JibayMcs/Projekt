//! `texture.niveaux` : niveaux d'entrée, gamma, luminosité, contraste, saturation, teinte,
//! inversion et opacité.

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct Niveaux;

impl PleinEcran for Niveaux {
    const ENTREES: &'static [&'static str] = &["entree"];
    // u.p = (luminosité, contraste, gamma, saturation), u.q = (teinte en radians,
    // inversion 0 ou 1, opacité, noir d'entrée), u.r.x = blanc d'entrée.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let e = textureSampleLevel(entree, smp, in.uv, 0.0);
    let plage = max(u.r.x - u.q.w, 0.0001);
    var c = clamp((e.rgb - vec3<f32>(u.q.w)) / plage, vec3<f32>(0.0), vec3<f32>(1.0));
    c = pow(c, vec3<f32>(1.0 / max(u.p.z, 0.0001)));
    c = c + vec3<f32>(u.p.x);
    c = (c - vec3<f32>(0.5)) * (1.0 + u.p.y) + vec3<f32>(0.5);
    let lum = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = mix(vec3<f32>(lum), c, u.p.w);
    // Rotation de la teinte dans l'espace YIQ, qui conserve la luminance.
    let yy = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    let ii = dot(c, vec3<f32>(0.596, -0.274, -0.322));
    let qq = dot(c, vec3<f32>(0.211, -0.523, 0.312));
    let cs = cos(u.q.x);
    let sn = sin(u.q.x);
    let i2 = ii * cs - qq * sn;
    let q2 = ii * sn + qq * cs;
    c = vec3<f32>(yy + 0.956 * i2 + 0.621 * q2, yy - 0.272 * i2 - 0.647 * q2, yy - 1.106 * i2 + 1.703 * q2);
    c = mix(c, vec3<f32>(1.0) - c, u.q.y);
    return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), e.a * u.q.z);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        let p = &ctx.params;
        Uniformes {
            p: [p.float("luminosite"), p.float("contraste"), p.float("gamma"), p.float("saturation")],
            q: [
                p.float("teinte").to_radians(),
                if p.booleen("inversion") { 1.0 } else { 0.0 },
                p.float("opacite"),
                p.float("noir"),
            ],
            r: [p.float("blanc"), 0.0, 0.0, 0.0],
            ..Default::default()
        }
    }
}

plein_ecran!("texture.niveaux", Niveaux);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn inversion_et_opacite() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = ajouter(&mut g, "texture.couleur");
        param(&mut g, c, "couleur", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
        let n = ajouter(&mut g, "texture.niveaux");
        lier(&mut g, c, n, "entree");
        param(&mut g, n, "inversion", ParamValue::Bool(true));
        param(&mut g, n, "opacite", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let p = e.read_rgba8(n).unwrap().get_pixel(3, 3).0;
        // Rouge inversé donne cyan ; l'opacité de 0,5 donne un alpha de 128.
        assert!(p[0] <= 1 && proche(p[1], 255) && proche(p[2], 255), "{p:?}");
        assert!(proche(p[3], 128), "{p:?}");
    }
}
