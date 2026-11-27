//! `texture.bruit` : bruit de valeur 3D (x, y, temps), animé si la vitesse n'est pas nulle.

use crate::{Contexte, Params, PleinEcran, Uniformes, plein_ecran};

struct Bruit;

impl PleinEcran for Bruit {
    // u.p = (échelle, temps animé, graine, 0)
    const FRAGMENT: &'static str = r#"
fn hache(c: vec3<f32>) -> f32 {
    var q = fract(c * 0.1031 + u.p.z * 0.0137);
    q = q + dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}

fn bruit_valeur(c: vec3<f32>) -> f32 {
    let i = floor(c);
    let f = fract(c);
    let w = f * f * (3.0 - 2.0 * f);
    let n000 = hache(i + vec3<f32>(0.0, 0.0, 0.0));
    let n100 = hache(i + vec3<f32>(1.0, 0.0, 0.0));
    let n010 = hache(i + vec3<f32>(0.0, 1.0, 0.0));
    let n110 = hache(i + vec3<f32>(1.0, 1.0, 0.0));
    let n001 = hache(i + vec3<f32>(0.0, 0.0, 1.0));
    let n101 = hache(i + vec3<f32>(1.0, 0.0, 1.0));
    let n011 = hache(i + vec3<f32>(0.0, 1.0, 1.0));
    let n111 = hache(i + vec3<f32>(1.0, 1.0, 1.0));
    return mix(
        mix(mix(n000, n100, w.x), mix(n010, n110, w.x), w.y),
        mix(mix(n001, n101, w.x), mix(n011, n111, w.x), w.y),
        w.z);
}

@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let n = bruit_valeur(vec3<f32>(in.uv * u.p.x * vec2<f32>(1.7777778, 1.0), u.p.y));
    return vec4<f32>(n, n, n, 1.0);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        let p = &ctx.params;
        Uniformes::p([p.float("echelle"), ctx.temps * p.float("vitesse"), p.entier("graine") as f32, 0.0])
    }

    fn temporel(params: &Params<'_>) -> bool {
        params.float("vitesse") != 0.0
    }
}

plein_ecran!("texture.bruit", Bruit);
