//! `texture.relief3d` : grille de N x M sommets déplacée en profondeur par la luminance de
//! `profondeur`, texturée par `couleur` (ou par `profondeur` si non reliée). Les sommets sont
//! générés dans le shader à partir de `vertex_index` : aucun tampon de sommets à gérer.
//! Rendu : surface éclairée (triangles), fil de fer (arêtes) ou points (carrés).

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
    let mode = u32(u.b.y);
    var g = vec2<u32>(0u, 0u);
    var s = vec2<f32>(0.0, 0.0);
    if mode == 0u {
        let cellule = i / 6u;
        g = vec2<u32>(cellule % (n - 1u), cellule / (n - 1u)) + coin_triangle(i % 6u);
    } else if mode == 1u {
        let cellule = i / 8u;
        g = vec2<u32>(cellule % (n - 1u), cellule / (n - 1u)) + coin_arete(i % 8u);
    } else {
        let point = i / 6u;
        g = vec2<u32>(point % n, point / n);
        s = coin_carre(i % 6u);
    }
    let uv = vec2<f32>(g) / vec2<f32>(f32(n - 1u), f32(m - 1u));
    var clip = u.vp * vec4<f32>(position(uv), 1.0);
    if mode == 2u {
        // Point : carré de taille en pixels, décalé dans l'espace écran après la projection.
        clip = vec4<f32>(clip.xy + s * u.b.z / u.c.xy * clip.w, clip.zw);
    }
    var rgb = textureSampleLevel(coul, smp, coord_image(uv), 0.0).rgb;
    if mode == 0u {
        let lumiere = normalize(vec3<f32>(0.4, 1.0, 0.3));
        rgb = rgb * (0.3 + 0.7 * abs(dot(normale(uv), lumiere)));
    }
    return Sortie(clip, vec4<f32>(rgb, 1.0));
}

@fragment
fn fs(e: Sortie) -> @location(0) vec4<f32> {
    return e.couleur;
}
"#;

#[derive(Default)]
struct Relief3d {
    etat: EtatGpu,
}

impl Operateur for Relief3d {
    fn temporel(&self, _params: &Params<'_>) -> bool {
        // Recalculé à chaque image : la caméra peut tourner et être pilotée par canaux.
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
        let mode = ctx.params.entier("mode").clamp(0, 2) as u32;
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
                mode as f32,
                ctx.params.float("taille_point"),
                ctx.temps,
            ],
            [l as f32, h as f32, 0.0, 0.0],
            [0.0; 4],
            fond,
            [0.0; 4],
            [0.0; 4],
        ];
        let tampon = scene_3d::tampon(&vp, &champs);
        let cellules = (n - 1) * (m - 1);
        let (cle, nb_sommets) = match mode {
            0 => ("texture.relief3d.surface", cellules * 6),
            1 => ("texture.relief3d.fil", cellules * 8),
            _ => ("texture.relief3d.points", n * m * 6),
        };
        let mut config = ConfigRendu3d::new(ctx.format_sortie());
        if mode == 1 {
            config.topologie = wgpu::PrimitiveTopology::LineList;
        }
        config.liaisons = LIAISONS.to_vec();
        let pipeline = ctx.pipeline_3d(cle, &config, || scene_3d::source(CORPS))?;
        let (profondeur, _) = self.etat.profondeur(ctx.device, "relief", l, h);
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
                nb_sommets,
                nb_instances: 1,
            },
        );
        Ok(Resultat::Image)
    }
}

operateur!("texture.relief3d", Relief3d);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};
    use std::collections::HashSet;

    /// Un dégradé noir vers blanc, relief visible : plusieurs teintes et pas un fond uni.
    #[test]
    fn un_degrade_donne_un_relief_visible() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let d = ajouter(&mut g, "texture.degrade");
        let r = ajouter(&mut g, "texture.relief3d");
        lier(&mut g, d, r, "profondeur");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert!(e.erreur(r).is_none(), "{:?}", e.erreur(r));
        let img = e.read_rgba8(r).unwrap();
        let teintes: HashSet<[u8; 4]> = img.pixels().map(|p| p.0).collect();
        assert!(teintes.len() > 8, "{} teintes seulement", teintes.len());
        assert!(img.pixels().any(|p| p.0 != [0, 0, 0, 255]), "image uniforme");
    }

    /// Les canaux de la Caméra 3D remplacent les paramètres de caméra du relief : une caméra
    /// réglée à 90 degrés par canal donne la même image qu'un relief réglé à 90 degrés.
    #[test]
    fn la_camera_pilotee_par_canal_remplace_les_parametres() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let d = ajouter(&mut g, "texture.degrade");
        let cam = ajouter(&mut g, "canaux.camera3d");
        param(&mut g, cam, "azimut", ParamValue::Float(90.0));
        let lie = ajouter(&mut g, "texture.relief3d");
        lier(&mut g, d, lie, "profondeur");
        lier(&mut g, cam, lie, "camera");
        e.evaluate(g.graph(), 0.0, &[lie]).unwrap();
        let par_canal = e.read_rgba8(lie).unwrap();

        let Some(mut autre) = moteur() else { return };
        let mut h = History::new(Graph::new());
        let d2 = ajouter(&mut h, "texture.degrade");
        let direct = ajouter(&mut h, "texture.relief3d");
        lier(&mut h, d2, direct, "profondeur");
        param(&mut h, direct, "azimut", ParamValue::Float(90.0));
        autre.evaluate(h.graph(), 0.0, &[direct]).unwrap();
        assert_eq!(par_canal.as_raw(), autre.read_rgba8(direct).unwrap().as_raw());
    }
}
