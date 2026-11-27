//! `texture.incrustation_couleur` : chroma key. Les pixels proches de la couleur clé deviennent
//! transparents ; une transition douce, une suppression du débordement (la composante dominante
//! de la clé est ramenée à la hauteur des deux autres) et un mode masque.

use crate::{Contexte, PleinEcran, Uniformes, plein_ecran};

struct IncrustationCouleur;

impl PleinEcran for IncrustationCouleur {
    const ENTREES: &'static [&'static str] = &["entree"];
    // u.p = (tolérance, douceur, débordement, inverser 0 ou 1), u.q = couleur clé,
    // u.r.x = mode de sortie (0 image avec alpha, 1 masque).
    const FRAGMENT: &'static str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let e = textureSampleLevel(entree, smp, in.uv, 0.0);
    let cle = u.q.rgb;
    // Distance normalisée dans [0, 1] (la diagonale du cube RGB vaut racine de 3).
    let d = distance(e.rgb, cle) / sqrt(3.0);
    var a = smoothstep(u.p.x, u.p.x + max(u.p.y, 0.0001), d);
    if (u.p.w > 0.5) {
        a = 1.0 - a;
    }
    // Débordement : sur les composantes dominantes de la clé, l'excès au-dessus des autres
    // composantes est retiré. Une clé grise (trois composantes dominantes) n'est pas touchée.
    let mx = max(cle.r, max(cle.g, cle.b));
    let km = step(vec3<f32>(mx - 0.0001), cle);
    var c = e.rgb;
    if (dot(km, vec3<f32>(1.0)) < 2.5) {
        let om = vec3<f32>(1.0) - km;
        let limite = max(c.r * om.r, max(c.g * om.g, c.b * om.b));
        let exces = max(c - vec3<f32>(limite), vec3<f32>(0.0)) * km;
        c = c - exces * u.p.z;
    }
    if (u.r.x > 0.5) {
        return vec4<f32>(vec3<f32>(a), 1.0);
    }
    return vec4<f32>(c, e.a * a);
}
"#;

    fn uniformes(ctx: &Contexte<'_>) -> Uniformes {
        let p = &ctx.params;
        Uniformes {
            p: [
                p.float("tolerance"),
                p.float("douceur"),
                p.float("debordement"),
                if p.booleen("inverser") { 1.0 } else { 0.0 },
            ],
            q: p.couleur("couleur"),
            r: [p.entier("mode_sortie") as f32, 0.0, 0.0, 0.0],
            ..Default::default()
        }
    }
}

plein_ecran!("texture.incrustation_couleur", IncrustationCouleur);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn source(g: &mut History, couleur: [f32; 4]) -> projekt_graph::NodeId {
        let c = ajouter(g, "texture.couleur");
        param(g, c, "couleur", ParamValue::Couleur(couleur));
        c
    }

    #[test]
    fn pixel_cle_devient_transparent() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        // Couleur clé par défaut : vert pur.
        let c = source(&mut g, [0.0, 1.0, 0.0, 1.0]);
        let k = ajouter(&mut g, "texture.incrustation_couleur");
        lier(&mut g, c, k, "entree");
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let img = e.read_rgba8(k).unwrap();
        assert!(img.pixels().all(|p| p.0[3] == 0), "le vert clé doit être transparent");
    }

    #[test]
    fn autre_couleur_reste_opaque_et_inchangee() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = source(&mut g, [1.0, 0.0, 0.0, 1.0]);
        let k = ajouter(&mut g, "texture.incrustation_couleur");
        lier(&mut g, c, k, "entree");
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let p = e.read_rgba8(k).unwrap().get_pixel(3, 3).0;
        assert_eq!(p, [255, 0, 0, 255]);
    }

    #[test]
    fn inverser_et_masque() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let c = source(&mut g, [1.0, 0.0, 0.0, 1.0]);
        let k = ajouter(&mut g, "texture.incrustation_couleur");
        lier(&mut g, c, k, "entree");
        // Inversé : le rouge (hors clé) devient transparent.
        param(&mut g, k, "inverser", ParamValue::Bool(true));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        assert_eq!(e.read_rgba8(k).unwrap().get_pixel(3, 3).0[3], 0);
        // Mode masque, sans inversion : le rouge donne un masque blanc, opaque.
        param(&mut g, k, "inverser", ParamValue::Bool(false));
        param(&mut g, k, "mode_sortie", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.1, &[k]).unwrap();
        assert_eq!(e.read_rgba8(k).unwrap().get_pixel(3, 3).0, [255, 255, 255, 255]);
    }

    #[test]
    fn suppression_du_debordement() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        // Vert un peu délavé : son excès de vert au-dessus du rouge et du bleu (0,8 - 0,2) est retiré.
        let c = source(&mut g, [0.2, 0.8, 0.2, 1.0]);
        let k = ajouter(&mut g, "texture.incrustation_couleur");
        lier(&mut g, c, k, "entree");
        param(&mut g, k, "tolerance", ParamValue::Float(0.0));
        param(&mut g, k, "douceur", ParamValue::Float(0.0));
        param(&mut g, k, "debordement", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[k]).unwrap();
        let p = e.read_rgba8(k).unwrap().get_pixel(3, 3).0;
        assert!(p[3] == 255, "pixel visible attendu : {p:?}");
        assert!(proche(p[0], 51) && proche(p[1], 51) && proche(p[2], 51), "{p:?}");
    }
}
