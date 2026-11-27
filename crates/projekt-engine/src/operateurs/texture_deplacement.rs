//! `texture.deplacement` : chaque pixel de `entree` est pris à une position décalée selon la
//! carte `carte`. Source du décalage : la luminance (vecteur dans la direction choisie) ou les
//! canaux R et G (vecteur tourné de la direction). Intensité en fraction de la hauteur.

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct Deplacement;

impl PleinEcran for Deplacement {
    const ENTREES: &'static [&'static str] = &["entree", "carte"];
    // u.p = (cos, sin de la direction, intensité, mode) ; u.q.x = mode de bord.
    // u.globales.y / .z = largeur / hauteur : le décalage est calculé en hauteurs d'image.
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let aspect = u.globales.y / u.globales.z;
    let c = textureSampleLevel(carte, smp, in.uv, 0.0);
    var d = vec2<f32>(0.0);
    if (i32(round(u.p.w)) == 1) {
        // Canaux RG : vecteur (R - 0,5, G - 0,5), tourné de la direction.
        let v = vec2<f32>(c.r - 0.5, c.g - 0.5) * 2.0 * u.p.z;
        d = vec2<f32>(u.p.x * v.x - u.p.y * v.y, u.p.y * v.x + u.p.x * v.y);
    } else {
        // Luminance : vecteur dans la direction, de signe selon que la carte est claire ou sombre.
        let l = dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)) - 0.5;
        d = vec2<f32>(u.p.x, u.p.y) * (2.0 * l * u.p.z);
    }
    var uv = in.uv - vec2<f32>(d.x / aspect, d.y);
    let bord = i32(round(u.q.x));
    if (bord == 0 && (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0)) {
        return vec4<f32>(0.0);
    }
    if (bord == 1) {
        uv = fract(uv);
    } else if (bord == 2) {
        uv = clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0));
    }
    return textureSampleLevel(entree, smp, uv, 0.0);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        let p = &ctx.params;
        let angle = p.float("direction").to_radians();
        Uniformes {
            p: [angle.cos(), angle.sin(), p.float("intensite"), p.entier("mode") as f32],
            q: [p.entier("bord") as f32, 0.0, 0.0, 0.0],
            ..Default::default()
        }
    }
}

plein_ecran!("texture.deplacement", Deplacement);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    /// Une carte à 0,5 (luminance neutre) ne déplace rien ; une carte blanche décale l'image.
    #[test]
    fn une_carte_neutre_ne_deplace_rien_une_carte_blanche_decale() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let source = ajouter(&mut g, "texture.degrade");
        let carte = ajouter(&mut g, "texture.couleur");
        param(&mut g, carte, "couleur", ParamValue::Couleur([0.5, 0.5, 0.5, 1.0]));
        let dep = ajouter(&mut g, "texture.deplacement");
        lier(&mut g, source, dep, "entree");
        lier(&mut g, carte, dep, "carte");
        param(&mut g, dep, "intensite", ParamValue::Float(0.25));
        e.evaluate(g.graph(), 0.0, &[dep, source]).unwrap();
        let (avant, neutre) = (e.read_rgba8(source).unwrap(), e.read_rgba8(dep).unwrap());
        assert!(e.erreur(dep).is_none(), "{:?}", e.erreur(dep));
        for (a, b) in avant.as_raw().iter().zip(neutre.as_raw()) {
            assert!(proche(*a, *b), "carte neutre : {a} != {b}");
        }

        param(&mut g, carte, "couleur", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[dep]).unwrap();
        let decale = e.read_rgba8(dep).unwrap();
        assert_ne!(avant.as_raw(), decale.as_raw(), "la carte blanche ne déplace rien");
    }
}
