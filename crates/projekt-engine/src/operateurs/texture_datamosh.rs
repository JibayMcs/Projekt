//! `texture.datamosh` : effet de datamoshing (suppression des images clés).
//!
//! L'opérateur garde une image « moshée » accumulée. À chaque image, elle est déplacée par le
//! mouvement de la nouvelle image (`moshée(p) = moshée_précédente(p - d(p))`) au lieu d'être
//! remplacée par l'entrée : les pixels coulent. `figer` dose le mélange entre l'image courante
//! (0 : sortie = entrée, rien n'est estimé) et l'image déplacée (1 : plus aucune image clé).
//!
//! Le mouvement `d` vient de l'entrée « mouvement » (sortie du nœud Vidéo : grille de cellules
//! de 8 pixels, en pixels de la vidéo, positif vers la droite et le bas). Sans cette entrée, il
//! est estimé sur GPU sur des versions réduites de l'image, en pyramide : une recherche grossière
//! exhaustive au 1/8 (±16 pixels), puis, en mode « Qualité du mouvement » 1/4 (fin), un
//! affinage ±1 au 1/4 autour du résultat doublé. Le mode 1/8 (rapide) s'arrête au niveau grossier.
//! Un lissage 3x3 termine l'estimation. Les vecteurs estimés sont en pixels de la sortie.
//!
//! Autres réglages : intensité et amplification du mouvement, mélange final avec l'image
//! réelle, injection aléatoire de blocs de l'image courante (rendu glitch par macroblocs) et
//! réinitialisation (réinjecte une image clé).

use std::rc::Rc;

use projekt_graph::FormatTexture;

use crate::compute::PipelineCompute;
use crate::etat_gpu::EtatGpu;
use crate::liaisons::{Liaison, TypeLiaison};
use crate::{Contexte, Operateur, Resultat, TextureNoeud, Uniformes, entete, operateur};

/// Format des grilles de mouvement estimé et des images réduites (stockage compute, échantillonnable).
const FORMAT_CHAMP: FormatTexture = FormatTexture::Rgba16Float;

/// Passe de réduction : luminance de l'image par moyenne de blocs `u.x` x `u.x`. Écrit (l, l, l, 1).
const REDUCTION: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var sortie: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn reduire(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(sortie);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let k = i32(u.x);
    let dim = vec2<i32>(textureDimensions(source)) - vec2<i32>(1);
    let origine = vec2<i32>(id.xy) * k;
    var somme = 0.0;
    for (var j = 0; j < k; j++) {
        for (var i = 0; i < k; i++) {
            let c = textureLoad(source, clamp(origine + vec2<i32>(i, j), vec2<i32>(0), dim), 0);
            somme += dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        }
    }
    let l = somme / f32(k * k);
    textureStore(sortie, vec2<i32>(id.xy), vec4<f32>(l, l, l, 1.0));
}
"#;

/// Entête des passes d'appariement : uniforme, image courante et image précédente réduites.
/// `u.x` = côté d'une cellule (pixels de sortie), `u.z` = facteur de réduction de l'image lue.
const APPARIEMENT_ENTETE: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;
@group(0) @binding(1) var courante: texture_2d<f32>;
@group(0) @binding(2) var precedente: texture_2d<f32>;
"#;

/// Coût d'un déplacement `d` (pixels réduits) du bloc 4 x 4 en `origine`, et origine du bloc
/// centré sur une cellule. Légère préférence pour les petits déplacements (zones plates).
const COUT: &str = r#"
fn cout(origine: vec2<i32>, d: vec2<i32>, dim: vec2<i32>) -> f32 {
    var somme = 0.0;
    for (var j = 0; j < 4; j++) {
        for (var i = 0; i < 4; i++) {
            let p = origine + vec2<i32>(i, j);
            let a = textureLoad(courante, clamp(p, vec2<i32>(0), dim), 0).x;
            let c = textureLoad(precedente, clamp(p - d, vec2<i32>(0), dim), 0).x;
            somme += abs(a - c);
        }
    }
    return somme / 16.0 + 0.0005 * f32(abs(d.x) + abs(d.y));
}

fn origine_cellule(id: vec2<u32>, cellule: f32, facteur: f32) -> vec2<i32> {
    let centre = (vec2<f32>(id) + 0.5) * cellule / facteur;
    return vec2<i32>(floor(centre)) - vec2<i32>(2);
}
"#;

/// Niveau grossier (image au 1/8) : recherche exhaustive sur [-r, r] pixels réduits, `u.y` = r
/// (2, soit ±16 pixels de sortie), `u.z` = 8. Écrit le meilleur déplacement en pixels réduits
/// (dx, dy, coût, 1), tel que `courante(p) ~ precedente(p - d)`.
const GROSSIER: &str = r#"
@group(0) @binding(3) var sortie: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn grossier(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(sortie);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let dim = vec2<i32>(textureDimensions(courante)) - vec2<i32>(1);
    let origine = origine_cellule(id.xy, u.x, u.z);
    let r = i32(u.y);
    var meilleur = 1.0e9;
    var mv = vec2<i32>(0);
    for (var dy = -r; dy <= r; dy++) {
        for (var dx = -r; dx <= r; dx++) {
            let c = cout(origine, vec2<i32>(dx, dy), dim);
            if (c < meilleur) {
                meilleur = c;
                mv = vec2<i32>(dx, dy);
            }
        }
    }
    textureStore(sortie, vec2<i32>(id.xy), vec4<f32>(f32(mv.x), f32(mv.y), meilleur, 1.0));
}
"#;

/// Niveau fin (image au 1/4) : pas 1 sur ±1 autour du germe (le grossier doublé), en pixels de
/// sortie (`u.z` = 4). `u.w` = 0 (mode rapide) : pas d'affinage, le grossier est multiplié par 8.
const FIN: &str = r#"
@group(0) @binding(3) var grossier: texture_2d<f32>;
@group(0) @binding(4) var sortie: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn fin(@builtin(global_invocation_id) id: vec3<u32>) {
    let g = textureDimensions(sortie);
    if (id.x >= g.x || id.y >= g.y) {
        return;
    }
    let c = vec2<i32>(id.xy);
    let g8 = vec2<i32>(round(textureLoad(grossier, c, 0).xy));
    if (u.w < 0.5) {
        textureStore(sortie, c, vec4<f32>(f32(g8.x) * 8.0, f32(g8.y) * 8.0, 0.0, 1.0));
        return;
    }
    let dim = vec2<i32>(textureDimensions(courante)) - vec2<i32>(1);
    let origine = origine_cellule(id.xy, u.x, u.z);
    let germe = g8 * 2;
    var meilleur = 1.0e9;
    var mv = germe;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let d = germe + vec2<i32>(i, j);
            let cc = cout(origine, d, dim);
            if (cc < meilleur) {
                meilleur = cc;
                mv = d;
            }
        }
    }
    textureStore(sortie, c, vec4<f32>(f32(mv.x) * u.z, f32(mv.y) * u.z, meilleur, 1.0));
}
"#;

/// Passe de lissage 3x3 des vecteurs. `u.x` = force (0 : brut, 1 : moyenne du voisinage).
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

/// Grilles du mouvement estimé : vecteurs grossiers (1/8), bruts puis lissés.
struct Champ {
    grossier: TextureNoeud,
    brut: TextureNoeud,
    lisse: TextureNoeud,
}

impl Champ {
    /// Grilles de cellules de `bloc` pixels pour une image `l` x `h`.
    fn nouveau(device: &wgpu::Device, l: u32, h: u32, bloc: u32) -> Self {
        let (gl, gh) = (l.div_ceil(bloc), h.div_ceil(bloc));
        Self {
            grossier: crate::creer_texture(device, gl, gh, FORMAT_CHAMP, "datamosh.grossier"),
            brut: crate::creer_texture(device, gl, gh, FORMAT_CHAMP, "datamosh.brut"),
            lisse: crate::creer_texture(device, gl, gh, FORMAT_CHAMP, "datamosh.lisse"),
        }
    }

    fn adapte(&self, l: u32, h: u32, bloc: u32) -> bool {
        (self.brut.largeur, self.brut.hauteur) == (l.div_ceil(bloc), h.div_ceil(bloc))
    }
}

/// Luminance réduite de l'image courante et de la précédente, à un facteur donné.
struct Paire {
    courante: TextureNoeud,
    precedente: TextureNoeud,
}

/// Images réduites : au 1/8 (recherche grossière) et, en mode fin seulement, au 1/4 (affinage).
struct Reduites {
    huitieme: Paire,
    quart: Option<Paire>,
}

impl Reduites {
    fn nouvelles(device: &wgpu::Device, l: u32, h: u32, fine: bool) -> Self {
        let paire = |d: u32| Paire {
            courante: crate::creer_texture(
                device,
                l.div_ceil(d),
                h.div_ceil(d),
                FORMAT_CHAMP,
                "datamosh.reduite",
            ),
            precedente: crate::creer_texture(
                device,
                l.div_ceil(d),
                h.div_ceil(d),
                FORMAT_CHAMP,
                "datamosh.reduite",
            ),
        };
        Self {
            huitieme: paire(8),
            quart: fine.then(|| paire(4)),
        }
    }

    /// Les images au 1/4 ne sont allouées qu'en mode fin : un mode rapide les garde absentes, et
    /// le passage au mode fin recrée l'ensemble.
    fn adaptees(&self, l: u32, h: u32, fine: bool) -> bool {
        (!fine || self.quart.is_some()) && self.dimensions_ok(l, h)
    }

    fn dimensions_ok(&self, l: u32, h: u32) -> bool {
        (
            self.huitieme.courante.largeur,
            self.huitieme.courante.hauteur,
        ) == (l.div_ceil(8), h.div_ceil(8))
            && self.quart.as_ref().is_none_or(|q| {
                (q.courante.largeur, q.courante.hauteur) == (l.div_ceil(4), h.div_ceil(4))
            })
    }
}

/// Pipelines compute de l'estimation : réduction, grossier, fin, lissage.
struct PipelinesEstimation {
    reduction: Rc<PipelineCompute>,
    grossier: Rc<PipelineCompute>,
    fin: Rc<PipelineCompute>,
    lissage: Rc<PipelineCompute>,
}

/// Types de liaison de la recherche grossière : uniforme, deux images lues, une grille écrite.
fn types_grossier() -> [TypeLiaison; 4] {
    [
        TypeLiaison::Uniforme,
        TypeLiaison::Texture,
        TypeLiaison::Texture,
        TypeLiaison::TextureStockage(wgpu::TextureFormat::Rgba16Float),
    ]
}

/// Types de liaison de l'affinage : uniforme, deux images lues, la grille grossière, une grille écrite.
fn types_fin() -> [TypeLiaison; 5] {
    [
        TypeLiaison::Uniforme,
        TypeLiaison::Texture,
        TypeLiaison::Texture,
        TypeLiaison::Texture,
        TypeLiaison::TextureStockage(wgpu::TextureFormat::Rgba16Float),
    ]
}

/// Une uniforme, une texture lue, une texture de stockage : réduction et lissage.
fn types_filtre() -> [TypeLiaison; 3] {
    [
        TypeLiaison::Uniforme,
        TypeLiaison::Texture,
        TypeLiaison::TextureStockage(wgpu::TextureFormat::Rgba16Float),
    ]
}

/// Réduit `source` vers `cible` (luminance, moyenne de blocs de `facteur` pixels).
fn reduire(
    device: &wgpu::Device,
    encodeur: &mut wgpu::CommandEncoder,
    pipeline: &PipelineCompute,
    source: &wgpu::TextureView,
    cible: &TextureNoeud,
    facteur: u32,
) {
    let u = [facteur as f32, 0.0, 0.0, 0.0];
    let groupes = [cible.largeur.div_ceil(8), cible.hauteur.div_ceil(8), 1];
    pipeline.executer(
        device,
        encodeur,
        &[
            Liaison::Uniforme(bytemuck::bytes_of(&u)),
            Liaison::Texture(source),
            Liaison::TextureStockage(&cible.vue),
        ],
        groupes,
    );
}

/// Encode l'estimation du mouvement entre `precedente` et `courante` (images pleine résolution,
/// même taille) dans `champ.lisse` : `courante(p) ~ precedente(p - d)`, `d` en pixels de sortie.
/// `fine` : affinage au 1/4 ; sinon le mouvement reste au pas du 1/8 (mode rapide).
#[allow(clippy::too_many_arguments)]
fn encoder_estimation(
    device: &wgpu::Device,
    encodeur: &mut wgpu::CommandEncoder,
    pipelines: &PipelinesEstimation,
    courante: &wgpu::TextureView,
    precedente: &wgpu::TextureView,
    reduites: &Reduites,
    champ: &Champ,
    bloc: u32,
    fine: bool,
    lissage: f32,
) {
    reduire(
        device,
        encodeur,
        &pipelines.reduction,
        courante,
        &reduites.huitieme.courante,
        8,
    );
    reduire(
        device,
        encodeur,
        &pipelines.reduction,
        precedente,
        &reduites.huitieme.precedente,
        8,
    );
    let groupes = [
        champ.brut.largeur.div_ceil(8),
        champ.brut.hauteur.div_ceil(8),
        1,
    ];

    // Niveau grossier : au 1/8, ±2 pixels réduits.
    let u = [bloc as f32, 2.0, 8.0, 0.0];
    pipelines.grossier.executer(
        device,
        encodeur,
        &[
            Liaison::Uniforme(bytemuck::bytes_of(&u)),
            Liaison::Texture(&reduites.huitieme.courante.vue),
            Liaison::Texture(&reduites.huitieme.precedente.vue),
            Liaison::TextureStockage(&champ.grossier.vue),
        ],
        groupes,
    );

    // Niveau fin : au 1/4, autour du grossier doublé (ou le grossier seul, en mode rapide).
    let (c_fin, p_fin) = if let (true, Some(quart)) = (fine, reduites.quart.as_ref()) {
        reduire(
            device,
            encodeur,
            &pipelines.reduction,
            courante,
            &quart.courante,
            4,
        );
        reduire(
            device,
            encodeur,
            &pipelines.reduction,
            precedente,
            &quart.precedente,
            4,
        );
        (&quart.courante.vue, &quart.precedente.vue)
    } else {
        (
            &reduites.huitieme.courante.vue,
            &reduites.huitieme.precedente.vue,
        )
    };
    let u = [bloc as f32, 0.0, 4.0, if fine { 1.0 } else { 0.0 }];
    pipelines.fin.executer(
        device,
        encodeur,
        &[
            Liaison::Uniforme(bytemuck::bytes_of(&u)),
            Liaison::Texture(c_fin),
            Liaison::Texture(p_fin),
            Liaison::Texture(&champ.grossier.vue),
            Liaison::TextureStockage(&champ.brut.vue),
        ],
        groupes,
    );

    let u = [lissage, 0.0, 0.0, 0.0];
    pipelines.lissage.executer(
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
    reduites: Option<Reduites>,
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

        let p = &ctx.params;
        let (figer, intensite, amplification) = (
            p.float("figer"),
            p.float("intensite"),
            p.float("amplification"),
        );
        let (melange, injection, lissage) =
            (p.float("melange"), p.float("injection"), p.float("lissage"));
        let bloc = if p.entier("taille_blocs") == 1 {
            16u32
        } else {
            8
        };
        let fine = p.entier("qualite_mouvement") != 1;
        // Dépendance au temps : `figer` et `injection` sont des taux « par image à 60 i/s ».
        // Pour une cadence différente, on les ramène à la durée écoulée (`k` images de 60 i/s) :
        // 1 - (1 - x)^k. Un dt nul n'avance jamais l'historique existant (voir le gel plus bas) :
        // il ne reste que le premier passage, qui garde k = 1.
        let k = if ctx.dt > 0.0 { ctx.dt * 60.0 } else { 1.0 };
        let (figer, injection) = (par_image(figer, k), par_image(injection, k));

        let p_copie = ctx.pipeline("texture.datamosh.copie", &["entree"], || {
            format!("{}{COPIE}", entete(&["entree"]))
        })?;
        let noms = ["entree", "moshe", "mouvement"];
        let p_moshe = ctx.pipeline("texture.datamosh.moshe", &noms, || {
            format!("{}{MOSHE}", entete(&noms))
        })?;
        let noms_sortie = ["moshe", "entree"];
        let p_sortie = ctx.pipeline("texture.datamosh.sortie", &noms_sortie, || {
            format!("{}{SORTIE}", entete(&noms_sortie))
        })?;

        // Toutes les créations de pipelines qui peuvent échouer passent avant la première écriture
        // (copie, estimation, moshe, sortie) : une erreur laisse les historiques intacts, et
        // l'image suivante lit bien l'image précédente.
        let externe = ctx
            .texture("mouvement")
            .map(|t| (t.vue.clone(), t.largeur, t.hauteur));
        // Rien à estimer si le mouvement est fourni, ou si l'image n'est pas figée (figer 0 : la
        // sortie est l'entrée).
        let estimation = if externe.is_none() && figer > 0.0 {
            let types_g = types_grossier();
            let types_i = types_fin();
            let types_f = types_filtre();
            let reduction =
                ctx.pipeline_compute("texture.datamosh.reduire", "reduire", &types_f, || {
                    REDUCTION.into()
                })?;
            let grossier =
                ctx.pipeline_compute("texture.datamosh.grossier", "grossier", &types_g, || {
                    format!("{APPARIEMENT_ENTETE}{COUT}{GROSSIER}")
                })?;
            let fin = ctx.pipeline_compute("texture.datamosh.fin", "fin", &types_i, || {
                format!("{APPARIEMENT_ENTETE}{COUT}{FIN}")
            })?;
            let lissage_pipe =
                ctx.pipeline_compute("texture.datamosh.lisser", "lisser", &types_f, || {
                    LISSAGE.into()
                })?;
            Some(PipelinesEstimation {
                reduction,
                grossier,
                fin,
                lissage: lissage_pipe,
            })
        } else {
            None
        };

        // Historiques : l'image moshée et la copie de l'entrée (pour estimer le mouvement).
        let (hm, moshe_neuf) = self.etat.texture_historique(ctx.device, "moshe", l, h, f);
        let (moshe_prec, moshe_ecr) = (hm.precedente().vue.clone(), hm.ecriture().vue.clone());
        let (he, entree_neuf) = self.etat.texture_historique(ctx.device, "entree", l, h, f);
        let (entree_prec, entree_ecr) = (he.precedente().vue.clone(), he.ecriture().vue.clone());
        let cle = ctx.params.booleen("reinitialiser") || moshe_neuf || entree_neuf;

        // Temps figé (dt = 0) sur un historique existant : une réévaluation au même instant (pause,
        // aperçu) ne doit pas faire couler l'image. La sortie reprend l'image moshée déjà calculée,
        // sans avancer ni l'historique ni l'estimation. Premier passage, réinitialisation et
        // changement de taille restent des passes normales (`cle`).
        if ctx.dt <= 0.0 && !cle {
            let u = Uniformes::p([melange, 0.0, 0.0, 0.0]);
            ctx.dessiner(&p_sortie, &sortie_vue, &u, &[&moshe_prec, &entree]);
            return Ok(Resultat::Image);
        }

        ctx.dessiner(&p_copie, &entree_ecr, &Uniformes::default(), &[&entree]);

        if figer <= 0.0 {
            // Pas de mouvement à appliquer : la moshée reprend l'image courante (sans estimation).
            ctx.dessiner(&p_copie, &moshe_ecr, &Uniformes::default(), &[&entree]);
        } else {
            // Mouvement : entrée « mouvement » (grille de cellules de 8 pixels de la vidéo, en
            // pixels de la vidéo) ou estimation GPU (vecteurs en pixels de la sortie).
            let (mouvement, echelle) = if let Some((vue, gl, gh)) = externe {
                (vue, [1.0 / (gl * 8) as f32, 1.0 / (gh * 8) as f32])
            } else {
                if !self.champ.as_ref().is_some_and(|c| c.adapte(l, h, bloc)) {
                    self.champ = Some(Champ::nouveau(ctx.device, l, h, bloc));
                }
                if !self.reduites.as_ref().is_some_and(|r| r.adaptees(l, h, fine)) {
                    self.reduites = Some(Reduites::nouvelles(ctx.device, l, h, fine));
                }
                let champ = self.champ.as_ref().expect("grille de mouvement");
                let reduites = self.reduites.as_ref().expect("images réduites");
                if !cle {
                    let pipelines = estimation.as_ref().expect("pipelines d'estimation");
                    encoder_estimation(
                        ctx.device,
                        &mut *ctx.encodeur,
                        pipelines,
                        &entree_ecr,
                        &entree_prec,
                        reduites,
                        champ,
                        bloc,
                        fine,
                        lissage,
                    );
                }
                (champ.lisse.vue.clone(), [1.0 / l as f32, 1.0 / h as f32])
            };

            let mut u = Uniformes {
                p: [figer, intensite * amplification, 0.0, injection],
                q: [
                    echelle[0],
                    echelle[1],
                    bloc as f32,
                    if cle { 1.0 } else { 0.0 },
                ],
                r: [ctx.temps, 0.0, 0.0, 0.0],
                ..Default::default()
            };
            u.globales = [ctx.temps, l as f32, h as f32, 0.0];
            ctx.dessiner(
                &p_moshe,
                &moshe_ecr,
                &u,
                &[&entree, &moshe_prec, &mouvement],
            );
        }
        let u = Uniformes::p([melange, 0.0, 0.0, 0.0]);
        ctx.dessiner(&p_sortie, &sortie_vue, &u, &[&moshe_ecr, &entree]);

        // L'image écrite devient la précédente (uniquement après une évaluation réussie).
        self.etat
            .texture_historique(ctx.device, "moshe", l, h, f)
            .0
            .permuter();
        self.etat
            .texture_historique(ctx.device, "entree", l, h, f)
            .0
            .permuter();
        Ok(Resultat::Image)
    }
}

/// Taux « par image à 60 i/s » ramené à `k` images de 60 i/s : 1 - (1 - x)^k.
fn par_image(x: f32, k: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powf(k)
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
            param(
                &mut g,
                mv,
                "couleur",
                ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]),
            );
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
        assert!(
            proche(pixel(&e, dm, 20), pixel(&e, source, 20)),
            "première image : image clé"
        );
        e.evaluate(g.graph(), 1.0, &[dm]).unwrap();
        assert!(e.erreur(dm).is_none(), "{:?}", e.erreur(dm));
        let (s18, s19, s20) = (
            pixel(&e, source, 18),
            pixel(&e, source, 19),
            pixel(&e, source, 20),
        );
        assert!(
            proche(pixel(&e, dm, 20), s19),
            "un pixel de décalage : {} != {s19}",
            pixel(&e, dm, 20)
        );
        e.evaluate(g.graph(), 2.0, &[dm]).unwrap();
        assert!(
            proche(pixel(&e, dm, 20), s18),
            "deux pixels de décalage : {} != {s18}",
            pixel(&e, dm, 20)
        );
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

    /// Réévaluation au même instant (dt = 0) : l'image moshée ne doit pas avancer, comme les
    /// autres nœuds temporels. Sans le gel, un mouvement constant décalerait l'image d'une passe.
    #[test]
    fn a_dt_nul_l_image_moshee_ne_coule_pas() {
        let Some(mut e) = moteur() else { return };
        let (g, source, dm) = montage(true, 1.0);
        e.evaluate(g.graph(), 0.0, &[dm, source]).unwrap();
        e.evaluate(g.graph(), 1.0, &[dm]).unwrap();
        assert!(e.erreur(dm).is_none(), "{:?}", e.erreur(dm));
        let avant = e.read_rgba8(dm).unwrap();
        // Forcer la réévaluation du nœud sans que le temps bouge.
        e.set_ableton(None);
        e.evaluate(g.graph(), 1.0, &[dm]).unwrap();
        assert!(e.erreur(dm).is_none(), "{:?}", e.erreur(dm));
        let apres = e.read_rgba8(dm).unwrap();
        assert!(
            avant.as_raw().iter().zip(apres.as_raw()).all(|(a, b)| proche(*a, *b)),
            "l'image a coulé pendant un dt nul : pixel 20 {} -> {}",
            avant.get_pixel(20, 10).0[0],
            apres.get_pixel(20, 10).0[0]
        );
    }

    /// Même durée (1 s) évaluée à 30 i/s et à 60 i/s : même image persistante, à deux niveaux
    /// près. La source est une rampe de luminance en fonction du temps ; le mouvement est estimé
    /// nul (rampe uniforme), sans injection ni mélange avec l'image réelle : seul `figer` agit.
    #[test]
    fn meme_rendu_a_30_et_60_images_par_seconde() {
        let Some(mut e) = moteur() else { return };
        let mut resultats = Vec::new();
        for cadence in [30u32, 60] {
            let mut g = History::new(Graph::new());
            let source = ajouter(&mut g, "texture.shader");
            param(
                &mut g,
                source,
                "code",
                ParamValue::Texte(
                    "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { let v = 0.2 * t; return vec4<f32>(v, v, v, 1.0); }"
                        .into(),
                ),
            );
            let dm = ajouter(&mut g, "texture.datamosh");
            lier(&mut g, source, dm, "entree");
            param(&mut g, dm, "figer", ParamValue::Float(0.1));
            param(&mut g, dm, "injection", ParamValue::Float(0.0));
            param(&mut g, dm, "melange", ParamValue::Float(0.0));
            e.evaluate(g.graph(), 0.0, &[dm]).unwrap();
            for i in 1..=cadence {
                e.evaluate(g.graph(), i as f32 / cadence as f32, &[dm]).unwrap();
            }
            assert!(e.erreur(dm).is_none(), "{:?}", e.erreur(dm));
            resultats.push(e.read_rgba8(dm).unwrap().get_pixel(20, 10).0[0]);
        }
        let (a, b) = (resultats[0], resultats[1]);
        assert!(a.abs_diff(b) <= 2, "30 i/s : {a}, 60 i/s : {b}");
        assert!(a > 20, "l'image persistante doit suivre la rampe : {a}");
    }

    #[test]
    fn les_taux_par_image_se_composent_d_une_cadence_a_l_autre() {
        for x in [0.05f32, 0.3, 0.9] {
            // Deux images de 1/120 s valent une image de 1/60 s, deux images de 1/60 s valent 1/30 s.
            let demi = par_image(x, 0.5);
            assert!(((1.0 - demi) * (1.0 - demi) - (1.0 - x)).abs() < 1e-5, "{x}");
            let double = par_image(x, 2.0);
            assert!(((1.0 - x) * (1.0 - x) - (1.0 - double)).abs() < 1e-5, "{x}");
        }
        assert!((par_image(0.4, 1.0) - 0.4).abs() < 1e-6);
        assert_eq!(par_image(0.0, 5.0), 0.0);
    }

    /// Un motif qui se déplace à vitesse constante (en pixels par seconde) : après 1 s, l'image
    /// moshée à 30 i/s et à 60 i/s doit rester proche, car le mouvement estimé par image est
    /// proportionnel à la durée de l'image et appliqué à chaque image.
    #[test]
    fn un_motif_en_mouvement_donne_le_meme_rendu_a_30_et_60_images_par_seconde() {
        let Some(mut e) = moteur() else { return };
        e.set_resolution(160, 112);
        let mut images = Vec::new();
        for cadence in [30u32, 60] {
            let mut g = History::new(Graph::new());
            let source = ajouter(&mut g, "texture.shader");
            param(
                &mut g,
                source,
                "code",
                ParamValue::Texte(
                    "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { let x = uv.x * 160.0 - 480.0 * t; let y = uv.y * 112.0; let v = 0.5 + 0.25 * sin(x * 0.21) + 0.25 * sin(x * 0.07 + y * 0.13); return vec4<f32>(v, v, v, 1.0); }"
                        .into(),
                ),
            );
            let dm = ajouter(&mut g, "texture.datamosh");
            lier(&mut g, source, dm, "entree");
            param(&mut g, dm, "figer", ParamValue::Float(0.5));
            param(&mut g, dm, "injection", ParamValue::Float(0.0));
            param(&mut g, dm, "melange", ParamValue::Float(0.0));
            param(&mut g, dm, "qualite_mouvement", ParamValue::Int(0));
            e.evaluate(g.graph(), 0.0, &[dm]).unwrap();
            for i in 1..=cadence {
                e.evaluate(g.graph(), i as f32 / cadence as f32, &[dm]).unwrap();
            }
            assert!(e.erreur(dm).is_none(), "{:?}", e.erreur(dm));
            images.push(e.read_rgba8(dm).unwrap());
        }
        let (a, b) = (&images[0], &images[1]);
        let ecart: f32 = a
            .as_raw()
            .iter()
            .zip(b.as_raw())
            .map(|(x, y)| f32::from(x.abs_diff(*y)) / 255.0)
            .sum::<f32>()
            / a.as_raw().len() as f32;
        assert!(ecart < 0.12, "écart moyen entre 30 et 60 i/s : {ecart}");
    }

    #[test]
    fn le_mode_rapide_n_alloue_pas_les_images_au_quart() {
        let Some(e) = moteur() else { return };
        let rapide = Reduites::nouvelles(e.device(), 160, 112, false);
        assert!(rapide.quart.is_none());
        assert!(rapide.adaptees(160, 112, false));
        assert!(!rapide.adaptees(160, 112, true), "le mode fin doit recréer les images au 1/4");
        let fin = Reduites::nouvelles(e.device(), 160, 112, true);
        assert!(fin.adaptees(160, 112, true) && fin.adaptees(160, 112, false));
        assert!(!fin.adaptees(320, 112, true));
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
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ligne),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: l,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        e.queue().submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        tampon.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        e.device()
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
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

    /// Image « motif » (quatre ondes de directions et fréquences variées) décalée de `(dx, dy)` :
    /// `f(x - dx, y - dy)`. Les fréquences sont basses : la période dominante, à l'échelle réduite,
    /// reste plus grande que le rayon de recherche (au-delà, l'appariement confond des périodes).
    /// Un motif à deux ondes laisserait une vallée de coût ambiguë (problème d'ouverture).
    fn texture_motif(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        w: u32,
        h: u32,
        dx: i32,
        dy: i32,
    ) -> wgpu::TextureView {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test.motif"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let mut octets = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let (x, y) = ((x - dx) as f32, (y - dy) as f32);
                let s = 0.35 * (0.12 * x + 0.05 * y).sin()
                    + 0.3 * (-0.09 * x + 0.13 * y + 1.0).sin()
                    + 0.2 * (0.11 * x - 0.13 * y + 2.0).sin()
                    + 0.15 * (0.06 * x + 0.15 * y).cos();
                let v = (127.5 + 100.0 * s).clamp(0.0, 255.0) as u8;
                octets.extend_from_slice(&[v, v, v, 255]);
            }
        }
        queue.write_texture(
            texture.as_image_copy(),
            &octets,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * 4),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        texture.create_view(&Default::default())
    }

    /// Pipelines d'estimation compilés comme à l'exécution.
    fn pipelines_de_test(device: &wgpu::Device) -> PipelinesEstimation {
        let (types_g, types_i, types_f) = (types_grossier(), types_fin(), types_filtre());
        PipelinesEstimation {
            reduction: Rc::new(
                PipelineCompute::compiler(device, "test.reduire", REDUCTION, "reduire", &types_f)
                    .unwrap(),
            ),
            grossier: Rc::new(
                PipelineCompute::compiler(
                    device,
                    "test.grossier",
                    &format!("{APPARIEMENT_ENTETE}{COUT}{GROSSIER}"),
                    "grossier",
                    &types_g,
                )
                .unwrap(),
            ),
            fin: Rc::new(
                PipelineCompute::compiler(
                    device,
                    "test.fin",
                    &format!("{APPARIEMENT_ENTETE}{COUT}{FIN}"),
                    "fin",
                    &types_i,
                )
                .unwrap(),
            ),
            lissage: Rc::new(
                PipelineCompute::compiler(device, "test.lisser", LISSAGE, "lisser", &types_f)
                    .unwrap(),
            ),
        }
    }

    /// L'estimation retrouve des translations connues, aux deux tailles de bloc, en mode fin
    /// (1/4) et en mode rapide (1/8). Les translations multiples de 8 pixels sont exactes ; les
    /// autres ne le sont qu'à un pas du 1/8 près (tolérance : 8 pixels de sortie).
    #[test]
    fn l_estimation_gpu_retrouve_une_translation_connue() {
        let Some(e) = moteur() else { return };
        let device = e.device();
        const W: u32 = 160;
        const H: u32 = 112;
        // Marge (pixels de sortie) : le mouvement près du bord n'est pas observable.
        const MARGE: f32 = 32.0;
        let pipelines = pipelines_de_test(device);
        let precedente = texture_motif(device, e.queue(), W, H, 0, 0);
        let reduites = Reduites::nouvelles(device, W, H, true);
        for fine in [true, false] {
            for (bloc, (dx, dy)) in [
                (8u32, (8, -8)),
                (8, (-16, 8)),
                (8, (3, -2)),
                (16, (8, 8)),
                (16, (0, 0)),
            ] {
                let champ = Champ::nouveau(device, W, H, bloc);
                let (gl, gh) = (W.div_ceil(bloc), H.div_ceil(bloc));
                let courante = texture_motif(device, e.queue(), W, H, dx, dy);
                let mut enc = device.create_command_encoder(&Default::default());
                encoder_estimation(
                    device,
                    &mut enc,
                    &pipelines,
                    &courante,
                    &precedente,
                    &reduites,
                    &champ,
                    bloc,
                    fine,
                    // Sans lissage : on teste l'appariement brut, cellule par cellule.
                    0.0,
                );
                e.queue().submit(Some(enc.finish()));
                let v = lire_rgba16f(&e, &champ.lisse);
                let exact = dx % 8 == 0 && dy % 8 == 0;
                let tol = if exact { 0.01 } else { 8.0 };
                let mut n = 0;
                for cy in 0..gh {
                    for cx in 0..gl {
                        let (px, py) =
                            ((cx * bloc + bloc / 2) as f32, (cy * bloc + bloc / 2) as f32);
                        if px < MARGE
                            || px >= W as f32 - MARGE
                            || py < MARGE
                            || py >= H as f32 - MARGE
                        {
                            continue;
                        }
                        let i = ((cy * gl + cx) * 4) as usize;
                        assert!(
                            (v[i] - dx as f32).abs() <= tol && (v[i + 1] - dy as f32).abs() <= tol,
                            "fin {fine}, bloc {bloc}, cellule ({cx},{cy}) : {:?} au lieu de {:?}",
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

    /// Banc (ignoré par défaut, `--ignored --nocapture`) : temps GPU d'une estimation 1080p,
    /// médiane et moyenne sur N passages encadrés par des requêtes de temps (horodatages). Le
    /// périphérique du banc est créé ici avec `TIMESTAMP_QUERY_INSIDE_ENCODERS` ; sans cette
    /// fonctionnalité, le banc le signale et ne mesure rien.
    #[test]
    #[ignore]
    fn banc_estimation_1080p() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adaptateur =
            match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("BANC : pas d'adaptateur ({e})");
                    return;
                }
            };
        let requis =
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        if !adaptateur.features().contains(requis) {
            eprintln!(
                "BANC : requêtes de temps indisponibles sur {}",
                adaptateur.get_info().name
            );
            return;
        }
        let (device, queue) =
            pollster::block_on(adaptateur.request_device(&wgpu::DeviceDescriptor {
                label: Some("banc.datamosh"),
                required_features: requis,
                ..Default::default()
            }))
            .expect("périphérique du banc");

        let (l, h, bloc) = (1920u32, 1080u32, 8u32);
        let pipelines = pipelines_de_test(&device);
        let precedente = texture_motif(&device, &queue, l, h, 0, 0);
        let courante = texture_motif(&device, &queue, l, h, 6, -4);
        let champ = Champ::nouveau(&device, l, h, bloc);
        let reduites = Reduites::nouvelles(&device, l, h, true);
        const N: u32 = 100;
        let requetes = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("banc.requetes"),
            ty: wgpu::QueryType::Timestamp,
            count: 2 * N,
        });
        let taille = (2 * N) as u64 * 8;
        let resolu = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("banc.resolu"),
            size: taille,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let lecture = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("banc.lecture"),
            size: taille,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        for fine in [true, false] {
            // Un passage d'échauffement, puis N passages encadrés chacun par deux horodatages.
            for passe in 0..2 {
                let mut enc = device.create_command_encoder(&Default::default());
                for i in 0..N {
                    if passe == 1 {
                        enc.write_timestamp(&requetes, 2 * i);
                    }
                    encoder_estimation(
                        &device,
                        &mut enc,
                        &pipelines,
                        &courante,
                        &precedente,
                        &reduites,
                        &champ,
                        bloc,
                        fine,
                        0.5,
                    );
                    if passe == 1 {
                        enc.write_timestamp(&requetes, 2 * i + 1);
                    }
                }
                if passe == 1 {
                    enc.resolve_query_set(&requetes, 0..2 * N, &resolu, 0);
                    enc.copy_buffer_to_buffer(&resolu, 0, &lecture, 0, taille);
                }
                queue.submit(Some(enc.finish()));
            }
            let (tx, rx) = std::sync::mpsc::channel();
            lecture.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            rx.recv().unwrap().unwrap();
            let donnees = lecture.slice(..).get_mapped_range().unwrap();
            let marques: Vec<u64> = donnees
                .chunks_exact(8)
                .map(|c| u64::from_le_bytes(c.try_into().unwrap()))
                .collect();
            drop(donnees);
            lecture.unmap();
            let periode = queue.get_timestamp_period() as f64;
            let mut ms: Vec<f64> = (0..N as usize)
                .map(|i| (marques[2 * i + 1] - marques[2 * i]) as f64 * periode / 1e6)
                .collect();
            ms.sort_by(|a, b| a.total_cmp(b));
            let moyenne = ms.iter().sum::<f64>() / N as f64;
            let mode = if fine { "fin 1/4" } else { "rapide 1/8" };
            eprintln!(
                "BANC GPU estimation 1080p (bloc {bloc}, {mode}) : médiane {:.3} ms, moyenne {moyenne:.3} ms, min {:.3} ms, max {:.3} ms",
                ms[ms.len() / 2],
                ms[0],
                ms[ms.len() - 1]
            );
        }
    }
}
