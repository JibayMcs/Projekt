//! `texture.lidar` : nuage de points posé sur la profondeur de `profondeur`. Une ligne de
//! balayage parcourt l'image de haut en bas : chaque point est révélé quand la ligne passe
//! dessus, reste visible `persistance` secondes puis s'éteint. Bruit de mesure optionnel,
//! couleur par profondeur ou par texture, même caméra que le relief.

use super::scene_3d::{self, CHAMPS, LIAISONS};
use crate::etat_gpu::EtatGpu;
use crate::liaisons::Liaison;
use crate::rendu3d::{Cible3d, ConfigRendu3d, Dessin};
use crate::{Contexte, Operateur, Params, Resultat, operateur};

const CORPS: &str = r#"
struct Sortie {
    @builtin(position) pos: vec4<f32>,
    @location(0) couleur: vec4<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Sortie {
    let n = u32(u.a.x);
    let m = u32(u.a.y);
    let point = i / 6u;
    let g = vec2<u32>(point % n, point / n);
    let s = coin_carre(i % 6u);
    let uv = vec2<f32>(g) / vec2<f32>(f32(n - 1u), f32(m - 1u));

    // Balayage : la tête parcourt l'image (uv.y) à `c.w` allers par seconde. Un point révélé
    // par la tête reste visible `d.x` secondes, puis s'éteint (fondu). Sans balayage : tout visible.
    let vitesse = u.c.w;
    var fondu = 1.0;
    if vitesse > 0.0 {
        let age = fract(fract(u.b.w * vitesse) - uv.y);
        let secondes = age / vitesse;
        fondu = 1.0 - smoothstep(0.0, max(u.d.x, 0.001), secondes);
    }
    if fondu <= 0.0 {
        // Point éteint : sommet hors du cadre, il n'est pas rastérisé.
        return Sortie(vec4<f32>(2.0, 2.0, 2.0, 1.0), vec4<f32>(0.0));
    }

    // Bruit de mesure : décalage pseudo-aléatoire, renouvelé 30 fois par seconde.
    var p = position(uv);
    if u.c.z > 0.0 {
        let graine = (g.x + g.y * n) * 3u + u32(max(floor(u.b.w * 30.0), 0.0)) * 2654435761u;
        let j = vec3<f32>(bruit(graine), bruit(graine + 1u), bruit(graine + 2u)) - 0.5;
        p = p + j * 2.0 * u.c.z * u.a.w;
    }

    var clip = u.vp * vec4<f32>(p, 1.0);
    clip = vec4<f32>(clip.xy + s * u.b.z / u.c.xy * clip.w, clip.zw);

    var base: vec3<f32>;
    if u.d.y < 0.5 {
        base = mix(u.loin.rgb, u.proche.rgb, hauteur(uv));
    } else {
        base = textureSampleLevel(coul, smp, coord_image(uv), 0.0).rgb;
    }
    return Sortie(clip, vec4<f32>(mix(u.fond.rgb, base, fondu), 1.0));
}

@fragment
fn fs(e: Sortie) -> @location(0) vec4<f32> {
    return e.couleur;
}
"#;

#[derive(Default)]
struct Lidar {
    etat: EtatGpu,
}

impl Operateur for Lidar {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        // Le balayage et la caméra évoluent à chaque image.
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let (l, h) = (sortie.largeur, sortie.hauteur);
        let vue_profondeur = ctx
            .texture("profondeur")
            .ok_or("entrée « profondeur » non reliée")?
            .vue
            .clone();
        let vue_couleur = ctx
            .texture("couleur")
            .map_or_else(|| vue_profondeur.clone(), |t| t.vue.clone());
        let (n, m) = scene_3d::grille(ctx);
        let vp = scene_3d::camera(ctx, l as f32 / h as f32).vue_projection();
        let fond = ctx.params.couleur("fond");
        let champs: [[f32; 4]; CHAMPS] = [
            [
                n as f32,
                m as f32,
                ctx.params.float("relief"),
                ctx.params.float("taille"),
            ],
            [
                ctx.params.entier("forme") as f32,
                0.0,
                ctx.params.float("taille_point"),
                ctx.temps,
            ],
            [
                l as f32,
                h as f32,
                ctx.params.float("bruit"),
                ctx.params.float("balayage"),
            ],
            [
                ctx.params.float("persistance"),
                ctx.params.entier("source_couleur").clamp(0, 1) as f32,
                0.0,
                0.0,
            ],
            fond,
            ctx.params.couleur("proche"),
            ctx.params.couleur("loin"),
        ];
        let tampon = scene_3d::tampon(&vp, &champs);
        let mut config = ConfigRendu3d::new(ctx.format_sortie());
        config.liaisons = LIAISONS.to_vec();
        let pipeline = ctx.pipeline_3d("texture.lidar", &config, || scene_3d::source(CORPS))?;
        let (profondeur, _) = self.etat.profondeur(ctx.device, "lidar", l, h);
        let echantillonneur = ctx.sampler().clone();
        ctx.dessiner_3d(
            &pipeline,
            &Cible3d {
                couleur: &sortie.vue,
                profondeur: Some(&profondeur.vue),
                fond,
            },
            &[
                Liaison::Uniforme(bytemuck::cast_slice(&tampon[..])),
                Liaison::Texture(&vue_profondeur),
                Liaison::Texture(&vue_couleur),
                Liaison::Echantillonneur(&echantillonneur),
            ],
            &Dessin {
                sommets: &[],
                indices: None,
                nb_sommets: n * m * 6,
                nb_instances: 1,
            },
        );
        Ok(Resultat::Image)
    }
}

operateur!("texture.lidar", Lidar);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    /// Pixels allumés (non noirs) d'une image de lidar.
    fn points(img: &image::RgbaImage) -> Vec<bool> {
        img.pixels().map(|p| p.0 != [0, 0, 0, 255]).collect()
    }

    /// La ligne de balayage révèle des points différents selon sa position : à t = 0 la tête
    /// est en haut de l'image, à t = 0,5 s elle est au milieu, et les points s'éteignent après
    /// la persistance (0,2 s), donc les deux images n'ont pas les mêmes points allumés.
    #[test]
    fn le_balayage_revele_les_points_selon_sa_position() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let d = ajouter(&mut g, "texture.degrade");
        let l = ajouter(&mut g, "texture.lidar");
        lier(&mut g, d, l, "profondeur");
        param(&mut g, l, "balayage", ParamValue::Float(1.0));
        param(&mut g, l, "persistance", ParamValue::Float(0.2));
        e.evaluate(g.graph(), 0.0, &[l]).unwrap();
        assert!(e.erreur(l).is_none(), "{:?}", e.erreur(l));
        let debut = points(&e.read_rgba8(l).unwrap());
        e.evaluate(g.graph(), 0.5, &[l]).unwrap();
        let milieu = points(&e.read_rgba8(l).unwrap());
        assert!(debut.iter().any(|&p| p), "aucun point à t = 0");
        assert!(milieu.iter().any(|&p| p), "aucun point à t = 0,5");
        assert_ne!(debut, milieu, "le balayage ne change rien");
    }
}
