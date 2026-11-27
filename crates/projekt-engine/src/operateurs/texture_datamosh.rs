//! `texture.datamosh` : effet de datamoshing (suppression des images clés).
//!
//! L'opérateur garde une image « moshée » accumulée. À chaque image, elle est déplacée par le
//! mouvement de la nouvelle image (`moshée(p) = moshée_précédente(p - d(p))`) au lieu d'être
//! remplacée par l'entrée : les pixels coulent. `figer` dose le mélange entre l'image courante
//! (0 : sortie = entrée) et l'image déplacée (1 : plus aucune image clé).
//!
//! Le mouvement `d` vient de l'entrée « mouvement » (sortie du nœud Vidéo : grille de cellules
//! de 8 pixels, en pixels de la vidéo, positif vers la droite et le bas). Sans cette entrée, il
//! est estimé sur GPU, en deux passes compute : appariement de blocs (8x8 ou 16x16, somme des
//! différences de luminance sur une fenêtre de recherche entre l'image courante et la
//! précédente) puis lissage 3x3. Les vecteurs estimés sont en pixels de la sortie.
//!
//! Autres réglages : intensité et amplification du mouvement, mélange final avec l'image
//! réelle, injection aléatoire de blocs de l'image courante (rendu glitch par macroblocs) et
//! réinitialisation (réinjecte une image clé).

use projekt_graph::FormatTexture;

use crate::compute::PipelineCompute;
use crate::etat_gpu::EtatGpu;
use crate::liaisons::{Liaison, TypeLiaison};
use crate::{Contexte, Operateur, Resultat, TextureNoeud, Uniformes, entete, operateur};

/// Format des grilles de mouvement estimé (stockage compute, échantillonnable).
const FORMAT_CHAMP: FormatTexture = FormatTexture::Rgba16Float;

/// Passe 1 : un fil par bloc. `u.x` = côté du bloc, `u.y` = rayon de recherche. Écrit
/// (dx, dy, coût, 1) tel que `courante(p) ~ precedente(p - d)`.
const ESTIMATION: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var courante: texture_2d<f32>;
@group(0) @binding(2) var precedente: texture_2d<f32>;
@group(0) @binding(3) var sortie: texture_storage_2d<rgba16float, write>;

fn luma(c: vec4<f32>) -> f32 {
    return dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@compute @workgroup_size(8, 8)
fn estimer(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(sortie);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let dim = vec2<i32>(textureDimensions(courante)) - vec2<i32>(1);
    let b = i32(u.x);
    let r = i32(u.y);
    // 8 x 8 échantillons répartis dans le bloc.
    let pas = max(b / 8, 1);
    let origine = vec2<i32>(id.xy) * b;
    var meilleur = 1.0e9;
    var mv = vec2<i32>(0);
    for (var dy = -r; dy <= r; dy++) {
        for (var dx = -r; dx <= r; dx++) {
            var somme = 0.0;
            for (var j = 0; j < 8; j++) {
                for (var i = 0; i < 8; i++) {
                    let p = origine + vec2<i32>(i, j) * pas;
                    let a = luma(textureLoad(courante, clamp(p, vec2<i32>(0), dim), 0));
                    let c = luma(textureLoad(precedente, clamp(p - vec2<i32>(dx, dy), vec2<i32>(0), dim), 0));
                    somme += abs(a - c);
                }
            }
            // Légère préférence pour les petits déplacements (zones plates : mouvement nul).
            let cout = somme / 64.0 + 0.0005 * f32(abs(dx) + abs(dy));
            if (cout < meilleur) {
                meilleur = cout;
                mv = vec2<i32>(dx, dy);
            }
        }
    }
    textureStore(sortie, vec2<i32>(id.xy), vec4<f32>(f32(mv.x), f32(mv.y), meilleur, 1.0));
}
"#;

/// Passe 2 : lissage 3x3 des vecteurs. `u.x` = force (0 : brut, 1 : moyenne du voisinage).
const LISSAGE: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var brut: texture_2d<f32>;
@group(0) @binding(2) var sortie: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn lisser(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = vec2<i32>(textureDimensions(sortie));
    if (id.x >= u32(g.x) || id.y >= u32(g.y)) {
        return;
    }
    let c = vec2<i32>(id.xy);
    var somme = vec2<f32>(0.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            somme += textureLoad(brut, clamp(c + vec2<i32>(i, j), vec2<i32>(0), g - vec2<i32>(1)), 0).xy;
        }
    }
    let centre = textureLoad(brut, c, 0).xy;
    textureStore(sortie, c, vec4<f32>(mix(centre, somme / 9.0, u.x), 0.0, 1.0));
}
"#;

const COPIE: &str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    return textureSampleLevel(entree, smp, in.uv, 0.0);
}
"#;

/// Image moshée : déplacée par le mouvement, avec injection de blocs et image clé.
/// u.p = (figer, facteur de mouvement, 0, probabilité d'injection) ; u.q = (échelle uv x,
/// échelle uv y, côté de bloc, image clé) ; u.r.x = temps ; u.globales.yz = taille de l'image.
const MOSHE: &str = r#"
fn hachage(x: u32) -> u32 {
    var h = x;
    h = h ^ (h >> 16u);
    h = h * 0x7feb352du;
    h = h ^ (h >> 15u);
    h = h * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return h;
}

@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let cur = textureSampleLevel(entree, smp, in.uv, 0.0);
    if (u.q.w > 0.5) {
        return cur;
    }
    let m = textureSampleLevel(mouvement, smp, in.uv, 0.0).xy * u.p.y * u.q.xy;
    let deplacee = textureSampleLevel(moshe, smp, clamp(in.uv - m, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    var r = mix(cur, deplacee, u.p.x);
    if (u.p.w > 0.0) {
        let bloc = vec2<u32>(floor(in.uv * u.globales.yz / u.q.z));
        let h = hachage(bloc.x + hachage(bloc.y + hachage(bitcast<u32>(u.r.x))));
        if (f32(h & 0xffffffu) / 16777216.0 < u.p.w) {
            r = cur;
        }
    }
    return r;
}
"#;

/// Sortie : image moshée mélangée à l'image réelle (u.p.x = part de l'image réelle).
const SORTIE: &str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let m = textureSampleLevel(moshe, smp, in.uv, 0.0);
    let cur = textureSampleLevel(entree, smp, in.uv, 0.0);
    return mix(m, cur, u.p.x);
}
"#;

/// Grilles du mouvement estimé : vecteurs bruts puis lissés.
struct Champ {
    brut: TextureNoeud,
    lisse: TextureNoeud,
}

/// Types de liaison des deux passes compute.
fn types_estimation() -> [TypeLiaison; 4] {
    [
        TypeLiaison::Uniforme,
        TypeLiaison::Texture,
        TypeLiaison::Texture,
        TypeLiaison::TextureStockage(wgpu::TextureFormat::Rgba16Float),
    ]
}

fn types_lissage() -> [TypeLiaison; 3] {
    [TypeLiaison::Uniforme, TypeLiaison::Texture, TypeLiaison::TextureStockage(wgpu::TextureFormat::Rgba16Float)]
}

/// Rayon de recherche (en pixels) pour un côté de bloc.
fn rayon(bloc: u32) -> u32 {
    (bloc * 3 / 4).max(8)
}

/// Encode l'estimation du mouvement entre `precedente` et `courante` (même taille) dans
/// `champ.lisse` : `courante(p) ~ precedente(p - d)`, `d` en pixels de ces textures.
#[allow(clippy::too_many_arguments)]
fn encoder_estimation(
    device: &wgpu::Device,
    encodeur: &mut wgpu::CommandEncoder,
    pipelines: (&PipelineCompute, &PipelineCompute),
    courante: &wgpu::TextureView,
    precedente: &wgpu::TextureView,
    champ: &Champ,
    bloc: u32,
    lissage: f32,
) {
    let groupes = [champ.brut.largeur.div_ceil(8), champ.brut.hauteur.div_ceil(8), 1];
    let u = [bloc as f32, rayon(bloc) as f32, 0.0, 0.0];
    pipelines.0.executer(
        device,
        encodeur,
        &[
            Liaison::Uniforme(bytemuck::bytes_of(&u)),
            Liaison::Texture(courante),
            Liaison::Texture(precedente),
            Liaison::TextureStockage(&champ.brut.vue),
        ],
        groupes,
    );
    let u = [lissage, 0.0, 0.0, 0.0];
    pipelines.1.executer(
        device,
        encodeur,
        &[
            Liaison::Uniforme(bytemuck::bytes_of(&u)),
            Liaison::Texture(&champ.brut.vue),
            Liaison::TextureStockage(&champ.lisse.vue),
        ],
        groupes,
    );
}

#[derive(Default)]
struct Datamosh {
    /// Historiques « moshe » (image accumulée) et « entree » (copie de l'entrée courante).
    etat: EtatGpu,
    champ: Option<Champ>,
}

impl Operateur for Datamosh {
    fn temporel(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        if ctx.texture("entree").is_none() {
            return Err("l'entrée image n'est pas reliée".into());
        }
        let sortie = ctx.texture_sortie()?;
        let (l, h, f) = (sortie.largeur, sortie.hauteur, sortie.format);
        let sortie_vue = sortie.vue.clone();
        let entree = ctx.vue_ou_vide("entree");

        let p_copie = ctx.pipeline("texture.datamosh.copie", &["entree"], || format!("{}{COPIE}", entete(&["entree"])))?;
        let noms = ["entree", "moshe", "mouvement"];
        let p_moshe = ctx.pipeline("texture.datamosh.moshe", &noms, || format!("{}{MOSHE}", entete(&noms)))?;
        let noms_sortie = ["moshe", "entree"];
        let p_sortie =
            ctx.pipeline("texture.datamosh.sortie", &noms_sortie, || format!("{}{SORTIE}", entete(&noms_sortie)))?;

        // Toutes les créations de pipelines qui peuvent échouer passent avant la première écriture
        // (copie, estimation, moshe, sortie) : une erreur laisse les historiques intacts, et
        // l'image suivante lit bien l'image précédente.
        let externe = ctx.texture("mouvement").map(|t| (t.vue.clone(), t.largeur, t.hauteur));
        let estimation = if externe.is_none() {
            let types_e = types_estimation();
            let types_l = types_lissage();
            let pe = ctx.pipeline_compute("texture.datamosh.estimer", "estimer", &types_e, || ESTIMATION.into())?;
            let pl = ctx.pipeline_compute("texture.datamosh.lisser", "lisser", &types_l, || LISSAGE.into())?;
            Some((pe, pl))
        } else {
            None
        };

        // Historiques : l'image moshée et la copie de l'entrée (pour estimer le mouvement).
        let (hm, moshe_neuf) = self.etat.texture_historique(ctx.device, "moshe", l, h, f);
        let (moshe_prec, moshe_ecr) = (hm.precedente().vue.clone(), hm.ecriture().vue.clone());
        let (he, entree_neuf) = self.etat.texture_historique(ctx.device, "entree", l, h, f);
        let (entree_prec, entree_ecr) = (he.precedente().vue.clone(), he.ecriture().vue.clone());
        let cle = ctx.params.booleen("reinitialiser") || moshe_neuf || entree_neuf;

        let p = &ctx.params;
        let (figer, intensite, amplification) = (p.float("figer"), p.float("intensite"), p.float("amplification"));
        let (melange, injection, lissage) = (p.float("melange"), p.float("injection"), p.float("lissage"));
        let bloc = if p.entier("taille_blocs") == 1 { 16u32 } else { 8 };

        ctx.dessiner(&p_copie, &entree_ecr, &Uniformes::default(), &[&entree]);

        // Mouvement : entrée « mouvement » (grille de cellules de 8 pixels de la vidéo, en
        // pixels de la vidéo) ou estimation GPU (vecteurs en pixels de la sortie).
        let (mouvement, echelle) = if let Some((vue, gl, gh)) = externe {
            (vue, [1.0 / (gl * 8) as f32, 1.0 / (gh * 8) as f32])
        } else {
            let (gl, gh) = (l.div_ceil(bloc), h.div_ceil(bloc));
            if !self.champ.as_ref().is_some_and(|c| (c.brut.largeur, c.brut.hauteur) == (gl, gh)) {
                self.champ = Some(Champ {
                    brut: ctx.creer_texture(gl, gh, FORMAT_CHAMP),
                    lisse: ctx.creer_texture(gl, gh, FORMAT_CHAMP),
                });
            }
            let champ = self.champ.as_ref().expect("grille de mouvement");
            if !cle {
                let (pe, pl) = estimation.as_ref().expect("pipelines d'estimation");
                encoder_estimation(
                    ctx.device,
                    &mut *ctx.encodeur,
                    (pe, pl),
                    &entree_ecr,
                    &entree_prec,
                    champ,
                    bloc,
                    lissage,
                );
            }
            (champ.lisse.vue.clone(), [1.0 / l as f32, 1.0 / h as f32])
        };

        // Dépendance au temps : `figer` et `injection` sont des taux « par image à 60 i/s ».
        // Pour une cadence différente, on les ramène à la durée écoulée (`k` images de 60 i/s) :
        // 1 - (1 - x)^k. Le premier passage (dt = 0) garde k = 1, comme avant.
        let k = if ctx.dt > 0.0 { ctx.dt * 60.0 } else { 1.0 };
        let par_image = |x: f32| 1.0 - (1.0 - x.clamp(0.0, 1.0)).powf(k);
        let (figer, injection) = (par_image(figer), par_image(injection));
        let mut u = Uniformes {
            p: [figer, intensite * amplification, 0.0, injection],
            q: [echelle[0], echelle[1], bloc as f32, if cle { 1.0 } else { 0.0 }],
            r: [ctx.temps, 0.0, 0.0, 0.0],
            ..Default::default()
        };
        u.globales = [ctx.temps, l as f32, h as f32, 0.0];
        ctx.dessiner(&p_moshe, &moshe_ecr, &u, &[&entree, &moshe_prec, &mouvement]);
        let u = Uniformes::p([melange, 0.0, 0.0, 0.0]);
        ctx.dessiner(&p_sortie, &sortie_vue, &u, &[&moshe_ecr, &entree]);

        // L'image écrite devient la précédente (uniquement après une évaluation réussie).
        self.etat.texture_historique(ctx.device, "moshe", l, h, f).0.permuter();
        self.etat.texture_historique(ctx.device, "entree", l, h, f).0.permuter();
        Ok(Resultat::Image)
    }
}

operateur!("texture.datamosh", Datamosh);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn pixel(e: &crate::Engine, n: NodeId, x: u32) -> u8 {
        e.read_rgba8(n).unwrap().get_pixel(x, 10).0[0]
    }

    /// Dégradé -> datamosh, mouvement constant (rouge = 1 : 8 pixels de vidéo, soit un pixel
    /// de la sortie 64 pixels de large avec une amplification de 8) ; `figer` à régler.
    fn montage(avec_mouvement: bool, figer: f32) -> (History, NodeId, NodeId) {
        let mut g = History::new(Graph::new());
        let source = ajouter(&mut g, "texture.degrade");
        let dm = ajouter(&mut g, "texture.datamosh");
        lier(&mut g, source, dm, "entree");
        if avec_mouvement {
            let mv = ajouter(&mut g, "texture.couleur");
            param(&mut g, mv, "couleur", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
            lier(&mut g, mv, dm, "mouvement");
        }
        param(&mut g, dm, "figer", ParamValue::Float(figer));
        param(&mut g, dm, "amplification", ParamValue::Float(8.0));
        (g, source, dm)
    }

    #[test]
    fn avec_figer_a_zero_la_sortie_est_l_entree() {
        for avec in [true, false] {
            let Some(mut e) = moteur() else { return };
            let (g, source, dm) = montage(avec, 0.0);
            for t in 0..4 {
                e.evaluate(g.graph(), t as f32, &[dm, source]).unwrap();
                assert!(e.erreur(dm).is_none(), "{:?}", e.erreur(dm));
                let (a, b) = (e.read_rgba8(source).unwrap(), e.read_rgba8(dm).unwrap());
                for (x, y) in a.as_raw().iter().zip(b.as_raw()) {
                    assert!(proche(*x, *y), "image {t}, mouvement {avec} : {x} != {y}");
                }
            }
        }
    }

    #[test]
    fn avec_figer_a_un_et_un_mouvement_constant_l_image_accumulee_se_deplace() {
        let Some(mut e) = moteur() else { return };
        let (g, source, dm) = montage(true, 1.0);
        e.evaluate(g.graph(), 0.0, &[dm, source]).unwrap();
        assert!(proche(pixel(&e, dm, 20), pixel(&e, source, 20)), "première image : image clé");
        e.evaluate(g.graph(), 1.0, &[dm]).unwrap();
        assert!(e.erreur(dm).is_none(), "{:?}", e.erreur(dm));
        let (s18, s19, s20) = (pixel(&e, source, 18), pixel(&e, source, 19), pixel(&e, source, 20));
        assert!(proche(pixel(&e, dm, 20), s19), "un pixel de décalage : {} != {s19}", pixel(&e, dm, 20));
        e.evaluate(g.graph(), 2.0, &[dm]).unwrap();
        assert!(proche(pixel(&e, dm, 20), s18), "deux pixels de décalage : {} != {s18}", pixel(&e, dm, 20));
        assert!(!proche(pixel(&e, dm, 20), s20), "l'image n'a pas bougé");
    }

    #[test]
    fn reinitialiser_reinjecte_l_image_cle() {
        let Some(mut e) = moteur() else { return };
        let (mut g, source, dm) = montage(true, 1.0);
        for t in 0..3 {
            e.evaluate(g.graph(), t as f32, &[dm, source]).unwrap();
        }
        assert!(!proche(pixel(&e, dm, 20), pixel(&e, source, 20)));
        param(&mut g, dm, "reinitialiser", ParamValue::Bool(true));
        e.evaluate(g.graph(), 3.0, &[dm, source]).unwrap();
        assert!(proche(pixel(&e, dm, 20), pixel(&e, source, 20)));
    }

    #[test]
    fn sans_entree_mouvement_le_noeud_estime_le_mouvement_et_fonctionne() {
        let Some(mut e) = moteur() else { return };
        let (g, source, dm) = montage(false, 1.0);
        for t in 0..4 {
            e.evaluate(g.graph(), t as f32, &[dm, source]).unwrap();
            assert!(e.erreur(dm).is_none(), "{:?}", e.erreur(dm));
        }
        // Image fixe : mouvement estimé nul, l'image ne coule pas.
        assert!(proche(pixel(&e, dm, 20), pixel(&e, source, 20)));
    }

    /// Lit une texture Rgba16Float en flottants (4 par texel).
    fn lire_rgba16f(e: &crate::Engine, t: &TextureNoeud) -> Vec<f32> {
        let (l, h) = (t.largeur, t.hauteur);
        let ligne = (l * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let tampon = e.device().create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.champ"),
            size: (ligne * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = e.device().create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            t.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &tampon,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ligne), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
        );
        e.queue().submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        tampon.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        let donnees = tampon.slice(..).get_mapped_range().unwrap();
        let mut v = Vec::new();
        for y in 0..h {
            for c in donnees[(y * ligne) as usize..][..(l * 8) as usize].chunks_exact(2) {
                v.push(crate::f16_vers_f32(u16::from_le_bytes([c[0], c[1]])));
            }
        }
        v
    }

    fn bruit(x: i32, y: i32) -> u8 {
        let mut h = (x as u32).wrapping_mul(374761393).wrapping_add((y as u32).wrapping_mul(668265263));
        h = (h ^ (h >> 13)).wrapping_mul(1274126177);
        ((h ^ (h >> 16)) & 0xff) as u8
    }

    /// Image de bruit `W x H` dont le contenu est décalé de `(dx, dy)` : `f(x - dx, y - dy)`.
    fn texture_bruit(e: &crate::Engine, dx: i32, dy: i32) -> wgpu::TextureView {
        const W: u32 = 160;
        const H: u32 = 112;
        let texture = e.device().create_texture(&wgpu::TextureDescriptor {
            label: Some("test.bruit"),
            size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut octets = Vec::new();
        for y in 0..H as i32 {
            for x in 0..W as i32 {
                let v = bruit(x - dx, y - dy);
                octets.extend_from_slice(&[v, v, v, 255]);
            }
        }
        e.queue().write_texture(
            texture.as_image_copy(),
            &octets,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 4), rows_per_image: Some(H) },
            wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        );
        texture.create_view(&Default::default())
    }

    /// L'estimation de mouvement retrouve des translations connues, aux deux tailles de bloc.
    #[test]
    fn l_estimation_gpu_retrouve_une_translation_connue() {
        let Some(e) = moteur() else { return };
        let device = e.device();
        for (bloc, (dx, dy)) in [(8u32, (3, -2)), (8, (-5, 4)), (16, (7, 5)), (16, (0, 0))] {
            let (gl, gh) = (160u32.div_ceil(bloc), 112u32.div_ceil(bloc));
            let champ = Champ {
                brut: crate::creer_texture(device, gl, gh, FORMAT_CHAMP, "test.brut"),
                lisse: crate::creer_texture(device, gl, gh, FORMAT_CHAMP, "test.lisse"),
            };
            let precedente = texture_bruit(&e, 0, 0);
            let courante = texture_bruit(&e, dx, dy);
            let (types_e, types_l) = (types_estimation(), types_lissage());
            let pe = PipelineCompute::compiler(device, "test.estimer", ESTIMATION, "estimer", &types_e).unwrap();
            let pl = PipelineCompute::compiler(device, "test.lisser", LISSAGE, "lisser", &types_l).unwrap();
            let mut enc = device.create_command_encoder(&Default::default());
            encoder_estimation(device, &mut enc, (&pe, &pl), &courante, &precedente, &champ, bloc, 0.5);
            e.queue().submit(Some(enc.finish()));
            let v = lire_rgba16f(&e, &champ.lisse);
            // Blocs dont le voisinage 3x3 (lissage) est intérieur à l'image : le contenu et son
            // origine y sont connus.
            let mut n = 0;
            for cy in 2..gh as usize - 2 {
                for cx in 2..gl as usize - 2 {
                    let i = (cy * gl as usize + cx) * 4;
                    assert!(
                        (v[i] - dx as f32).abs() < 0.01 && (v[i + 1] - dy as f32).abs() < 0.01,
                        "bloc {bloc}, bloc ({cx},{cy}) : {:?} au lieu de {:?}",
                        (v[i], v[i + 1]),
                        (dx, dy)
                    );
                    n += 1;
                }
            }
            assert!(n > 0);
        }
    }
}
