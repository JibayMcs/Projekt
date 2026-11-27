//! `texture.rendu3d` : rend une scène 3D (objets avec matériau, lumières, caméra) dans une
//! texture. Une seule passe dessine le fond, puis un appel instancié par objet, avec
//! profondeur, MSAA optionnel et, pour le halo, une deuxième cible qui reçoit l'émission
//! seule. Le halo est cette émission floutée (deux itérations séparables à demi-résolution)
//! puis ajoutée à l'image. Voir `docs/scene-3d.md`.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use projekt_graph::FormatTexture;

use super::scene_3d;
use crate::etat_gpu::TamponProfondeur;
use crate::geometrie::Geometrie;
use crate::liaisons::{Liaison, TypeLiaison};
use crate::materiau::{GenreLumiere, Lumiere, Materiau};
use crate::operateur::TextureNoeud;
use crate::plein_ecran::{Uniformes, entete};
use crate::rendu3d::{Camera, ConfigRendu3d, Dessin, DispositionSommets, PasseScene, PipelineRendu3d};
use crate::{Contexte, Operateur, Params, Resultat, operateur};

const OBJETS_MAX: usize = 16;
const LUMIERES_MAX: usize = 4;

/// Déclarations communes : les uniformes de la scène (groupe 0, binding 0).
const SCENE_WGSL: &str = r#"
struct Scene {
    vp: mat4x4<f32>,
    // xyz : position de la caméra, w : temps en secondes
    camera: vec4<f32>,
    // rgb : couleur du brouillard, w : densité
    brouillard: vec4<f32>,
    // x : nombre de lumières, y : 1 si environnement, z : luminosité de l'environnement
    reglages: vec4<f32>,
    // Base de la caméra pour retrouver la direction d'un pixel : droite, haut, avant.
    droite: vec4<f32>,
    haut: vec4<f32>,
    avant: vec4<f32>,
    // xyz : direction vers la lumière ou position, w : 1 ambiante, 2 directionnelle, 3 ponctuelle
    lum_a: array<vec4<f32>, 4>,
    // rgb : couleur (intensité comprise), w : portée
    lum_b: array<vec4<f32>, 4>,
};
@group(0) @binding(0) var<uniform> scene: Scene;
"#;

/// Fond : triangle plein écran à la profondeur maximale, qui échantillonne l'environnement
/// (projection équirectangulaire) dans la direction du pixel.
const FOND_WGSL: &str = r#"
@group(0) @binding(1) var env: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

struct F { @builtin(position) pos: vec4<f32>, @location(0) ndc: vec2<f32> };
struct Sortie { @location(0) couleur: vec4<f32>, /*EMISSION_CHAMP*/ };

@vertex
fn vs(@builtin(vertex_index) i: u32) -> F {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return F(vec4<f32>(xy, 1.0, 1.0), xy);
}

@fragment
fn fs(i: F) -> Sortie {
    let d = normalize(scene.avant.xyz + i.ndc.x * scene.droite.xyz + i.ndc.y * scene.haut.xyz);
    let uv = vec2<f32>(atan2(d.x, -d.z) / 6.283185307 + 0.5, acos(clamp(d.y, -1.0, 1.0)) / 3.141592654);
    var o: Sortie;
    o.couleur = vec4<f32>(textureSampleLevel(env, smp, uv, 0.0).rgb * scene.reglages.z, 1.0);
    /*EMISSION_VALEUR*/
    return o;
}
"#;

/// Objets : sommets déplacés, éclairage de Blinn-Phong, émission, brouillard. L'utilisateur
/// peut redéfinir `materiau` (voir [`SHADER_PAR_DEFAUT`]), son code est placé AVANT ce module
/// pour que les numéros de ligne d'une erreur soient les siens.
const OBJET_WGSL: &str = r#"
struct Objet {
    couleur: vec4<f32>,
    // rgb : émission, w : rugosité
    emission: vec4<f32>,
    // x : texture de couleur, y : texture d'émission, z : déplacement, w : texture de déplacement
    options: vec4<f32>,
};
@group(0) @binding(1) var<uniform> objet: Objet;
@group(0) @binding(2) var tex_couleur: texture_2d<f32>;
@group(0) @binding(3) var tex_emission: texture_2d<f32>;
@group(0) @binding(4) var tex_deplacement: texture_2d<f32>;
@group(0) @binding(5) var smp: sampler;

struct Surface {
    couleur: vec4<f32>,
    emission: vec3<f32>,
    rugosite: f32,
    position: vec3<f32>,
    normale: vec3<f32>,
    uv: vec2<f32>,
    temps: f32,
};

struct S {
    @builtin(position) pos: vec4<f32>,
    @location(0) wp: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) c: vec4<f32>,
};
struct Sortie { @location(0) couleur: vec4<f32>, /*EMISSION_CHAMP*/ };

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@vertex
fn vs(
    @location(0) p: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) m0: vec4<f32>,
    @location(4) m1: vec4<f32>,
    @location(5) m2: vec4<f32>,
    @location(6) m3: vec4<f32>,
    @location(7) c: vec4<f32>,
) -> S {
    let m = mat4x4<f32>(m0, m1, m2, m3);
    // Cofacteurs de la partie 3x3 : la normale reste juste avec une échelle non uniforme.
    let nn = normalize(n.x * cross(m1.xyz, m2.xyz) + n.y * cross(m2.xyz, m0.xyz) + n.z * cross(m0.xyz, m1.xyz));
    var wp = (m * vec4<f32>(p, 1.0)).xyz;
    if objet.options.w > 0.5 {
        wp = wp + nn * luminance(textureSampleLevel(tex_deplacement, smp, uv, 0.0).rgb) * objet.options.z;
    }
    return S(scene.vp * vec4<f32>(wp, 1.0), wp, nn, uv, c);
}

@fragment
fn fs(i: S) -> Sortie {
    let v = normalize(scene.camera.xyz - i.wp);
    var n = normalize(i.n);
    if objet.options.w > 0.5 {
        // Surface déplacée : la normale d'origine ne convient plus, on prend celle de la facette.
        let g = cross(dpdx(i.wp), dpdy(i.wp));
        if dot(g, g) > 1e-18 {
            let gn = normalize(g);
            n = select(-gn, gn, dot(gn, n) >= 0.0);
        }
    }
    if dot(n, v) < 0.0 {
        n = -n;
    }
    var base = objet.couleur * i.c;
    if objet.options.x > 0.5 {
        base = base * textureSampleLevel(tex_couleur, smp, i.uv, 0.0);
    }
    var emission = objet.emission.rgb;
    if objet.options.y > 0.5 {
        emission = emission * textureSampleLevel(tex_emission, smp, i.uv, 0.0).rgb;
    }
    var s = Surface(base, emission, objet.emission.w, i.wp, n, i.uv, scene.camera.w);
    s = materiau(s);

    var diffus = vec3<f32>(0.0);
    var reflet = vec3<f32>(0.0);
    let expo = mix(256.0, 4.0, s.rugosite);
    let force = (1.0 - s.rugosite) * 0.6;
    for (var k = 0u; k < u32(scene.reglages.x); k = k + 1u) {
        let a = scene.lum_a[k];
        let b = scene.lum_b[k];
        let genre = i32(a.w + 0.5);
        if genre == 1 {
            diffus = diffus + b.rgb;
            continue;
        }
        var l = a.xyz;
        var att = 1.0;
        if genre == 3 {
            let d = a.xyz - s.position;
            let dist = max(length(d), 1e-4);
            l = d / dist;
            att = 1.0 / (1.0 + (dist * dist) / (b.w * b.w));
        }
        let ndl = max(dot(s.normale, l), 0.0);
        diffus = diffus + b.rgb * ndl * att;
        if ndl > 0.0 {
            let h = normalize(l + v);
            reflet = reflet + b.rgb * att * force * pow(max(dot(s.normale, h), 0.0), expo);
        }
    }
    var couleur = s.couleur.rgb * diffus + reflet + s.emission;
    let dist_camera = length(scene.camera.xyz - i.wp);
    let brume = 1.0 - exp(-scene.brouillard.w * dist_camera);
    couleur = mix(couleur, scene.brouillard.rgb, brume);
    var o: Sortie;
    o.couleur = vec4<f32>(couleur, 1.0);
    /*EMISSION_VALEUR*/
    return o;
}
"#;

/// Matériau par défaut : la surface telle quelle.
const SHADER_PAR_DEFAUT: &str = "fn materiau(s: Surface) -> Surface { return s; }\n";

/// Flou séparable à 9 prises : `u.p.xy` est le pas entre deux prises en coordonnées uv.
const FLOU_WGSL: &str = r#"
@fragment
fn fs(i: SortieSommet) -> @location(0) vec4<f32> {
    var somme = textureSample(src, smp, i.uv) * 0.227027;
    var poids = array<f32, 4>(0.1945946, 0.1216216, 0.054054, 0.016216);
    for (var k = 0; k < 4; k = k + 1) {
        let d = u.p.xy * f32(k + 1);
        somme = somme + (textureSample(src, smp, i.uv + d) + textureSample(src, smp, i.uv - d)) * poids[k];
    }
    return somme;
}
"#;

/// Image + halo (`u.p.x` : intensité du halo).
const COMPOSITE_WGSL: &str = r#"
@fragment
fn fs(i: SortieSommet) -> @location(0) vec4<f32> {
    let s = textureSample(scene_tex, smp, i.uv);
    let h = textureSample(halo_tex, smp, i.uv);
    return vec4<f32>(s.rgb + h.rgb * u.p.x, s.a);
}
"#;

/// Ressources dépendant de la taille, du format, du MSAA et du halo.
struct Cibles {
    cle: (u32, u32, FormatTexture, u32, bool),
    profondeur: TamponProfondeur,
    ms_couleur: Option<wgpu::TextureView>,
    ms_emission: Option<wgpu::TextureView>,
    /// Halo seulement : image de la scène, émission, deux textures de flou (demi-résolution).
    scene: Option<TextureNoeud>,
    emission: Option<TextureNoeud>,
    flou: Option<[TextureNoeud; 2]>,
}

#[derive(Default)]
pub(crate) struct Rendu3d {
    cibles: Option<Cibles>,
    /// Une dernière scène avait un shader de matériau : elle dépend du temps.
    avec_shader: bool,
    info: Option<String>,
}

/// Réglages d'un rendu, lus des paramètres.
pub(crate) struct Reglages {
    profondeur: bool,
    fond: [f32; 4],
    environnement: f32,
    brouillard: [f32; 4],
    halo: f32,
    halo_rayon: f32,
    echantillons: u32,
    eclairage_defaut: bool,
}

impl Reglages {
    fn depuis(p: &Params<'_>) -> Self {
        let b = p.couleur("brouillard_couleur");
        Self {
            profondeur: p.booleen("profondeur"),
            fond: p.couleur("fond"),
            environnement: p.float("environnement_intensite"),
            brouillard: [b[0], b[1], b[2], p.float("brouillard").max(0.0)],
            halo: p.float("halo").max(0.0),
            halo_rayon: p.float("halo_rayon").max(1.0),
            echantillons: if p.entier("msaa") == 1 { 4 } else { 1 },
            eclairage_defaut: p.booleen("eclairage_defaut"),
        }
    }
}

fn texture_ms(device: &wgpu::Device, l: u32, h: u32, format: wgpu::TextureFormat, n: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("projekt.rendu3d.ms"),
            size: wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: n,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn empreinte(texte: &str) -> u64 {
    let mut h = DefaultHasher::new();
    texte.hash(&mut h);
    h.finish()
}

const EMISSION_OBJET: &str = "o.emission = vec4<f32>(s.emission * (1.0 - brume), 1.0);";

/// Remplace les marqueurs de la deuxième cible (émission pour le halo).
fn avec_emission(source: &str, halo: bool, valeur: &str) -> String {
    if halo {
        source
            .replace("/*EMISSION_CHAMP*/", "@location(1) emission: vec4<f32>,")
            .replace("/*EMISSION_VALEUR*/", valeur)
    } else {
        source.replace("/*EMISSION_CHAMP*/", "").replace("/*EMISSION_VALEUR*/", "")
    }
}

impl Rendu3d {
    /// Rend la scène dans la texture de sortie du nœud. `objets` : géométries (avec leur
    /// matériau éventuel) ; `lumieres` : au plus [`LUMIERES_MAX`].
    pub(crate) fn rendre(
        &mut self,
        ctx: &mut Contexte<'_>,
        objets: &[Rc<Geometrie>],
        lumieres: &[Lumiere],
        camera: &Camera,
        r: &Reglages,
    ) -> Result<(), String> {
        let sortie = ctx.texture_sortie()?;
        let (l, h) = (sortie.largeur, sortie.hauteur);
        let device = ctx.device;
        let format = ctx.format_sortie();
        let defaut = Materiau::default();
        let materiau_de = |g: &'_ Rc<Geometrie>| g.materiau.clone();
        let emissifs = objets.iter().any(|g| materiau_de(g).is_some_and(|m| m.emet()));
        let halo = r.halo > 0.0 && emissifs;
        let environnement = ctx.texture("environnement").map(|t| t.vue.clone());

        // Cibles : (re)créées quand la taille, le format, le MSAA ou le halo changent.
        let cle = (l, h, sortie.format, r.echantillons, halo);
        if self.cibles.as_ref().is_none_or(|c| c.cle != cle) {
            let multi = r.echantillons > 1;
            let demi = ((l / 2).max(1), (h / 2).max(1));
            self.cibles = Some(Cibles {
                cle,
                profondeur: TamponProfondeur::avec_echantillons(device, l, h, r.echantillons),
                ms_couleur: multi.then(|| texture_ms(device, l, h, format, r.echantillons)),
                ms_emission: (multi && halo).then(|| texture_ms(device, l, h, format, r.echantillons)),
                scene: halo.then(|| ctx.creer_texture(l, h, sortie.format)),
                emission: halo.then(|| ctx.creer_texture(l, h, sortie.format)),
                flou: halo.then(|| [ctx.creer_texture(demi.0, demi.1, sortie.format), ctx.creer_texture(demi.0, demi.1, sortie.format)]),
            });
        }

        // Pipelines (un par shader de matériau distinct) : compilés avant d'ouvrir la passe.
        let comparaison = if r.profondeur { wgpu::CompareFunction::Less } else { wgpu::CompareFunction::Always };
        let dispositions = vec![
            DispositionSommets {
                pas: wgpu::VertexStepMode::Vertex,
                stride: 32,
                attributs: vec![
                    (wgpu::VertexFormat::Float32x3, 0),
                    (wgpu::VertexFormat::Float32x3, 12),
                    (wgpu::VertexFormat::Float32x2, 24),
                ],
            },
            DispositionSommets {
                pas: wgpu::VertexStepMode::Instance,
                stride: 80,
                attributs: (0..5).map(|k| (wgpu::VertexFormat::Float32x4, k * 16)).collect(),
            },
        ];
        let mut config = ConfigRendu3d::new(format);
        config.echantillons = r.echantillons;
        config.deuxieme_cible = halo;
        config.comparaison = comparaison;
        config.dispositions = dispositions;
        config.liaisons = vec![
            TypeLiaison::Uniforme,
            TypeLiaison::Uniforme,
            TypeLiaison::TextureFiltrable,
            TypeLiaison::TextureFiltrable,
            TypeLiaison::TextureFiltrable,
            TypeLiaison::Echantillonneur,
        ];

        struct Dessin3d {
            geometrie: Rc<Geometrie>,
            pipeline: Rc<PipelineRendu3d>,
            uniformes: [f32; 12],
            vues: [wgpu::TextureView; 3],
        }
        let mut dessins: Vec<Dessin3d> = Vec::new();
        let mut instances = 0usize;
        self.avec_shader = false;
        for (numero, g) in objets.iter().enumerate() {
            if g.instances.is_empty() || g.maillage.indices.is_empty() {
                continue;
            }
            instances += g.instances.len();
            let m = g.materiau.as_deref().unwrap_or(&defaut);
            let code = m.shader.as_deref().filter(|s| !s.trim().is_empty());
            self.avec_shader |= code.is_some();
            let cle_pipeline = format!(
                "rendu3d.objet.{}.{}.{}.{:x}",
                r.echantillons,
                halo,
                r.profondeur,
                code.map_or(0, empreinte)
            );
            let pipeline = ctx
                .pipeline_3d(&cle_pipeline, &config, || {
                    let source = format!("{}\n{}{}", code.unwrap_or(""), SCENE_WGSL, OBJET_WGSL);
                    let source = if code.is_some() { source } else { format!("{source}\n{SHADER_PAR_DEFAUT}") };
                    avec_emission(&source, halo, EMISSION_OBJET)
                })
                .map_err(|e| {
                    if code.is_some() { format!("matériau de l'objet {} : {e}", numero + 1) } else { e }
                })?;
            let (tex_couleur, tex_emission, tex_depl) = (
                m.texture_couleur.clone().or_else(|| g.maillage.vue_texture(device, ctx.queue).cloned()),
                m.texture_emission.clone(),
                m.texture_deplacement.clone(),
            );
            let vide = || ctx.vue_ou_vide("");
            let options = [
                f32::from(tex_couleur.is_some()),
                f32::from(tex_emission.is_some()),
                m.deplacement,
                f32::from(tex_depl.is_some() && m.deplacement != 0.0),
            ];
            dessins.push(Dessin3d {
                geometrie: g.clone(),
                pipeline,
                uniformes: [
                    m.couleur[0],
                    m.couleur[1],
                    m.couleur[2],
                    m.couleur[3],
                    m.emission[0],
                    m.emission[1],
                    m.emission[2],
                    m.rugosite,
                    options[0],
                    options[1],
                    options[2],
                    options[3],
                ],
                vues: [
                    tex_couleur.unwrap_or_else(vide),
                    tex_emission.unwrap_or_else(vide),
                    tex_depl.unwrap_or_else(vide),
                ],
            });
        }

        // Fond : pipeline d'environnement si une texture est reliée.
        let pipeline_fond = match &environnement {
            Some(_) => {
                let mut c = ConfigRendu3d::new(format);
                c.echantillons = r.echantillons;
                c.deuxieme_cible = halo;
                c.ecriture_profondeur = false;
                c.comparaison = wgpu::CompareFunction::LessEqual;
                c.liaisons = vec![TypeLiaison::Uniforme, TypeLiaison::TextureFiltrable, TypeLiaison::Echantillonneur];
                let cle = format!("rendu3d.fond.{}.{}", r.echantillons, halo);
                Some(ctx.pipeline_3d(&cle, &c, || avec_emission(&format!("{SCENE_WGSL}{FOND_WGSL}"), halo, "o.emission = vec4<f32>(0.0);"))?)
            }
            None => None,
        };

        // Uniformes de la scène.
        let mut u: Vec<f32> = camera.vue_projection().iter().flatten().copied().collect();
        u.extend([camera.position[0], camera.position[1], camera.position[2], ctx.temps]);
        u.extend(r.brouillard);
        u.extend([lumieres.len() as f32, f32::from(environnement.is_some()), r.environnement, 0.0]);
        let avant = normaliser(soustraire(camera.cible, camera.position));
        let droite = normaliser(vectoriel(avant, camera.haut));
        let haut = vectoriel(droite, avant);
        let t = (camera.champ_de_vision.to_radians() / 2.0).tan();
        for (v, k) in [(droite, t * camera.aspect), (haut, t), (avant, 1.0)] {
            u.extend([v[0] * k, v[1] * k, v[2] * k, 0.0]);
        }
        let mut lum_a = [[0.0f32; 4]; LUMIERES_MAX];
        let mut lum_b = [[0.0f32; 4]; LUMIERES_MAX];
        for (k, lu) in lumieres.iter().take(LUMIERES_MAX).enumerate() {
            lum_a[k] = match lu.genre {
                GenreLumiere::Ambiante => [0.0, 0.0, 0.0, 1.0],
                GenreLumiere::Directionnelle => {
                    let d = normaliser(lu.direction);
                    [-d[0], -d[1], -d[2], 2.0]
                }
                GenreLumiere::Ponctuelle => [lu.position[0], lu.position[1], lu.position[2], 3.0],
            };
            lum_b[k] = [lu.couleur[0], lu.couleur[1], lu.couleur[2], lu.portee];
        }
        u.extend(lum_a.iter().flatten());
        u.extend(lum_b.iter().flatten());
        let uniformes_scene: &[u8] = bytemuck::cast_slice(&u);

        // La passe : fond, puis un appel par objet.
        let echantillonneur = ctx.sampler().clone();
        let cibles = self.cibles.as_ref().expect("cibles créées");
        let destination = cibles.scene.as_ref().map_or(&sortie.vue, |s| &s.vue);
        let emission_vue = cibles.emission.as_ref().map(|e| &e.vue);
        let multi = r.echantillons > 1;
        let passe_scene = PasseScene {
            couleur: if multi { cibles.ms_couleur.as_ref().expect("cible MSAA") } else { destination },
            resolution: multi.then_some(destination),
            deuxieme: match (halo, multi) {
                (false, _) => None,
                (true, true) => Some((cibles.ms_emission.as_ref().expect("émission MSAA"), emission_vue)),
                (true, false) => Some((emission_vue.expect("émission"), None)),
            },
            profondeur: &cibles.profondeur.vue,
            fond: if environnement.is_some() { [0.0, 0.0, 0.0, 1.0] } else { r.fond },
        };
        {
            let mut passe = passe_scene.ouvrir(ctx.encodeur);
            if let (Some(p), Some(env)) = (&pipeline_fond, &environnement) {
                p.dessiner_dans(
                    device,
                    &mut passe,
                    &[Liaison::Uniforme(uniformes_scene), Liaison::Texture(env), Liaison::Echantillonneur(&echantillonneur)],
                    &Dessin { sommets: &[], indices: None, nb_sommets: 3, nb_instances: 1 },
                );
            }
            for d in &dessins {
                let tampons = d.geometrie.maillage.tampons(device);
                let inst = d.geometrie.tampon_instances(device);
                d.pipeline.dessiner_dans(
                    device,
                    &mut passe,
                    &[
                        Liaison::Uniforme(uniformes_scene),
                        Liaison::Uniforme(bytemuck::cast_slice(&d.uniformes)),
                        Liaison::Texture(&d.vues[0]),
                        Liaison::Texture(&d.vues[1]),
                        Liaison::Texture(&d.vues[2]),
                        Liaison::Echantillonneur(&echantillonneur),
                    ],
                    &Dessin {
                        sommets: &[&tampons.sommets, inst],
                        indices: Some((&tampons.indices, tampons.nb_indices)),
                        nb_sommets: 0,
                        nb_instances: d.geometrie.instances.len() as u32,
                    },
                );
            }
        }

        // Halo : flou de l'émission puis addition à l'image.
        if halo {
            let (scene, emission, flou) = {
                let c = self.cibles.as_ref().expect("cibles");
                (c.scene.clone().expect("scene"), c.emission.clone().expect("emission"), c.flou.clone().expect("flou"))
            };
            let p_flou = ctx.pipeline("rendu3d.flou", &["src"], || format!("{}{FLOU_WGSL}", entete(&["src"])))?;
            let p_comp = ctx.pipeline("rendu3d.composite", &["scene_tex", "halo_tex"], || {
                format!("{}{COMPOSITE_WGSL}", entete(&["scene_tex", "halo_tex"]))
            })?;
            let pas = r.halo_rayon / 4.0;
            let (px, py) = (pas / l as f32, pas / h as f32);
            let mut source = &emission;
            for _ in 0..2 {
                ctx.dessiner(&p_flou, &flou[0].vue, &Uniformes::p([px, 0.0, 0.0, 0.0]), &[&source.vue]);
                ctx.dessiner(&p_flou, &flou[1].vue, &Uniformes::p([0.0, py, 0.0, 0.0]), &[&flou[0].vue]);
                source = &flou[1];
            }
            ctx.dessiner(&p_comp, &sortie.vue, &Uniformes::p([r.halo, 0.0, 0.0, 0.0]), &[&scene.vue, &flou[1].vue]);
        }
        self.info = Some(format!(
            "{} objets, {} instances, {} lumières{}",
            dessins.len(),
            instances,
            lumieres.len(),
            if halo { ", halo" } else { "" }
        ));
        Ok(())
    }
}

fn soustraire(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vectoriel(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn normaliser(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
    [v[0] / n, v[1] / n, v[2] / n]
}

impl Operateur for Rendu3d {
    fn temporel(&self, params: &Params<'_>) -> bool {
        params.float("rotation") != 0.0 || self.avec_shader
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let r = Reglages::depuis(&ctx.params);
        let objets: Vec<Rc<Geometrie>> = (1..=OBJETS_MAX)
            .filter_map(|i| ctx.geometrie(&format!("objet{i}")).cloned())
            .filter(|g| g.lumiere.is_none())
            .collect();
        let mut lumieres: Vec<Lumiere> = (1..=LUMIERES_MAX)
            .filter_map(|i| ctx.geometrie(&format!("lumiere{i}")).and_then(|g| g.lumiere))
            .collect();
        if lumieres.is_empty() && r.eclairage_defaut {
            lumieres = vec![
                Lumiere {
                    genre: GenreLumiere::Ambiante,
                    couleur: [0.25, 0.25, 0.28],
                    direction: [0.0, -1.0, 0.0],
                    position: [0.0; 3],
                    portee: 1.0,
                },
                Lumiere {
                    genre: GenreLumiere::Directionnelle,
                    couleur: [0.9, 0.9, 0.85],
                    direction: [-0.4, -0.7, -0.6],
                    position: [0.0; 3],
                    portee: 1.0,
                },
            ];
        }
        let aspect = sortie.largeur as f32 / sortie.hauteur.max(1) as f32;
        let mut camera = scene_3d::camera(ctx, aspect);
        camera.proche = ctx.params.float("proche");
        camera.loin = ctx.params.float("loin").max(camera.proche * 2.0);
        self.rendre(ctx, &objets, &lumieres, &camera, &r)?;
        Ok(Resultat::Image)
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }
}

operateur!("texture.rendu3d", Rendu3d);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    /// Sphère de rayon 1 posée en (x, y, z), avec un matériau émissif de la couleur donnée.
    fn objet_emissif(g: &mut History, position: [f32; 3], couleur: [f32; 4]) -> NodeId {
        let s = ajouter(g, "geometrie.sphere");
        let t = ajouter(g, "geometrie.transformation");
        lier(g, s, t, "entree");
        param(g, t, "position_x", ParamValue::Float(position[0]));
        param(g, t, "position_y", ParamValue::Float(position[1]));
        param(g, t, "position_z", ParamValue::Float(position[2]));
        let m = ajouter(g, "geometrie.materiau");
        lier(g, t, m, "geometrie");
        param(g, m, "couleur", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]));
        param(g, m, "emission_couleur", ParamValue::Couleur(couleur));
        param(g, m, "emission_intensite", ParamValue::Float(1.0));
        m
    }

    /// Rendu 3D sans éclairage ni halo ni MSAA (pixels exacts), caméra de face à 6 unités.
    fn rendu(g: &mut History) -> NodeId {
        let r = ajouter(g, "texture.rendu3d");
        param(g, r, "eclairage_defaut", ParamValue::Bool(false));
        param(g, r, "halo", ParamValue::Float(0.0));
        param(g, r, "msaa", ParamValue::Int(0));
        param(g, r, "azimut", ParamValue::Float(0.0));
        param(g, r, "elevation", ParamValue::Float(0.0));
        param(g, r, "distance", ParamValue::Float(6.0));
        param(g, r, "fond", ParamValue::Couleur([0.0, 0.0, 1.0, 1.0]));
        r
    }

    fn pixel(e: &Engine, n: NodeId, x: u32, y: u32) -> [u8; 4] {
        e.read_rgba8(n).unwrap().get_pixel(x, y).0
    }

    #[test]
    fn deux_spheres_a_des_profondeurs_differentes_s_occultent() {
        let Some(mut e) = moteur() else { return };
        // Quel que soit l'ordre des entrées, la sphère proche (rouge) masque la lointaine (verte).
        for proche_en_premier in [true, false] {
            let mut g = History::new(Graph::new());
            let proche = objet_emissif(&mut g, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]);
            let loin = objet_emissif(&mut g, [0.0, 0.0, -1.0], [0.0, 1.0, 0.0, 1.0]);
            let r = rendu(&mut g);
            let (a, b) = if proche_en_premier { (proche, loin) } else { (loin, proche) };
            lier(&mut g, a, r, "objet1");
            lier(&mut g, b, r, "objet2");
            e.evaluate(g.graph(), 0.0, &[r]).unwrap();
            assert_eq!(e.erreur(r), None);
            assert_eq!(pixel(&e, r, 32, 18), [255, 0, 0, 255], "la sphère proche doit masquer la lointaine");
            assert_eq!(pixel(&e, r, 1, 1), [0, 0, 255, 255], "le fond reste bleu");
        }
    }

    #[test]
    fn sans_test_de_profondeur_le_dernier_objet_recouvre() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let proche = objet_emissif(&mut g, [0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0]);
        let loin = objet_emissif(&mut g, [0.0, 0.0, -1.0], [0.0, 1.0, 0.0, 1.0]);
        let r = rendu(&mut g);
        param(&mut g, r, "profondeur", ParamValue::Bool(false));
        lier(&mut g, proche, r, "objet1");
        lier(&mut g, loin, r, "objet2");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(pixel(&e, r, 32, 18), [0, 255, 0, 255]);
    }

    #[test]
    fn l_emission_est_visible_sans_aucune_lumiere() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let soleil = objet_emissif(&mut g, [0.0; 3], [1.0, 0.5, 0.0, 1.0]);
        // Un objet sans émission, sans lumière : noir.
        let s = ajouter(&mut g, "geometrie.sphere");
        let sombre = ajouter(&mut g, "geometrie.materiau");
        lier(&mut g, s, sombre, "geometrie");
        let r = rendu(&mut g);
        lier(&mut g, soleil, r, "objet1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(pixel(&e, r, 32, 18), [255, 128, 0, 255]);

        let r2 = rendu(&mut g);
        lier(&mut g, sombre, r2, "objet1");
        e.evaluate(g.graph(), 0.0, &[r2]).unwrap();
        assert_eq!(pixel(&e, r2, 32, 18), [0, 0, 0, 255], "sans lumière ni émission, l'objet est noir");
    }

    #[test]
    fn la_lumiere_directionnelle_eclaire_la_face_tournee_vers_elle() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let s = ajouter(&mut g, "geometrie.sphere");
        let m = ajouter(&mut g, "geometrie.materiau");
        lier(&mut g, s, m, "geometrie");
        param(&mut g, m, "couleur", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0]));
        param(&mut g, m, "rugosite", ParamValue::Float(1.0));
        let soleil = ajouter(&mut g, "geometrie.lumiere");
        param(&mut g, soleil, "genre", ParamValue::Int(1));
        // Rayons vers -Z : éclaire la face qui regarde +Z, donc celle que voit la caméra.
        param(&mut g, soleil, "direction", ParamValue::Vec3([0.0, 0.0, -1.0]));
        let r = rendu(&mut g);
        lier(&mut g, m, r, "objet1");
        lier(&mut g, soleil, r, "lumiere1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.erreur(r), None);
        let p = pixel(&e, r, 32, 18);
        assert!(p[0] >= 250 && p[0] == p[1] && p[1] == p[2], "{p:?}");

        // Rayons vers +Z : la face visible reste dans l'ombre.
        param(&mut g, soleil, "direction", ParamValue::Vec3([0.0, 0.0, 1.0]));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        assert_eq!(pixel(&e, r, 32, 18), [0, 0, 0, 255]);

        // Une lumière ambiante éclaire sans direction, à moitié d'intensité ici.
        param(&mut g, soleil, "genre", ParamValue::Int(0));
        param(&mut g, soleil, "intensite", ParamValue::Float(0.5));
        e.evaluate(g.graph(), 0.2, &[r]).unwrap();
        let p = pixel(&e, r, 32, 18);
        assert!((127..=128).contains(&p[0]), "{p:?}");
    }

    #[test]
    fn la_lumiere_ponctuelle_s_affaiblit_avec_la_distance() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let s = ajouter(&mut g, "geometrie.sphere");
        let m = ajouter(&mut g, "geometrie.materiau");
        lier(&mut g, s, m, "geometrie");
        param(&mut g, m, "rugosite", ParamValue::Float(1.0));
        let lampe = ajouter(&mut g, "geometrie.lumiere");
        param(&mut g, lampe, "genre", ParamValue::Int(2));
        param(&mut g, lampe, "position", ParamValue::Vec3([0.0, 0.0, 3.0]));
        param(&mut g, lampe, "portee", ParamValue::Float(2.0));
        let r = rendu(&mut g);
        lier(&mut g, m, r, "objet1");
        lier(&mut g, lampe, r, "lumiere1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        let proche = pixel(&e, r, 32, 18)[0];
        param(&mut g, lampe, "position", ParamValue::Vec3([0.0, 0.0, 9.0]));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        let loin = pixel(&e, r, 32, 18)[0];
        assert!(proche > loin + 40 && loin > 0, "proche {proche}, loin {loin}");
    }

    #[test]
    fn la_camera_du_noeud_canaux_pilote_la_vue() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let planete = objet_emissif(&mut g, [2.0, 0.0, 0.0], [1.0, 1.0, 1.0, 1.0]);
        let r = rendu(&mut g);
        lier(&mut g, planete, r, "objet1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(pixel(&e, r, 32, 18), [0, 0, 255, 255], "la sphère est à droite du centre");

        let cam = ajouter(&mut g, "canaux.camera3d");
        param(&mut g, cam, "azimut", ParamValue::Float(0.0));
        param(&mut g, cam, "elevation", ParamValue::Float(0.0));
        param(&mut g, cam, "distance", ParamValue::Float(6.0));
        param(&mut g, cam, "cible_x", ParamValue::Float(2.0));
        g.apply(projekt_graph::Command::Connect { from: (cam, "sortie".into()), to: (r, "camera".into()) }).unwrap();
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        assert_eq!(pixel(&e, r, 32, 18), [255, 255, 255, 255], "la caméra suit la cible de la Caméra 3D");
    }

    #[test]
    fn le_halo_deborde_autour_d_un_objet_emissif() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let soleil = objet_emissif(&mut g, [0.0; 3], [1.0, 1.0, 0.0, 1.0]);
        let r = rendu(&mut g);
        param(&mut g, r, "fond", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]));
        param(&mut g, r, "distance", ParamValue::Float(10.0));
        lier(&mut g, soleil, r, "objet1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        // Rayon apparent d'environ 5 pixels sur 64x36 : le pixel (32 + 9) est hors de la sphère.
        let sans = pixel(&e, r, 41, 18);
        param(&mut g, r, "halo", ParamValue::Float(2.0));
        param(&mut g, r, "halo_rayon", ParamValue::Float(12.0));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        assert_eq!(e.erreur(r), None);
        let avec = pixel(&e, r, 41, 18);
        assert_eq!(sans, [0, 0, 0, 255]);
        assert!(avec[0] > 10 && avec[1] > 10, "le halo doit éclairer le fond : {avec:?}");
        assert_eq!(avec[2], 0, "le halo est jaune comme l'émission");
        assert_eq!(pixel(&e, r, 32, 18), [255, 255, 0, 255], "le cœur de l'objet reste net");
    }

    #[test]
    fn le_msaa_adoucit_le_bord_d_une_sphere() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let s = objet_emissif(&mut g, [0.0; 3], [1.0, 1.0, 1.0, 1.0]);
        let r = rendu(&mut g);
        param(&mut g, r, "fond", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]));
        lier(&mut g, s, r, "objet1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        let intermediaires = |e: &Engine| {
            e.read_rgba8(r).unwrap().pixels().filter(|p| p.0[0] > 10 && p.0[0] < 245).count()
        };
        let sans = intermediaires(&e);
        param(&mut g, r, "msaa", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        assert_eq!(e.erreur(r), None);
        let avec = intermediaires(&e);
        assert!(avec > sans, "le MSAA doit produire des pixels de bord intermédiaires ({sans} puis {avec})");
        assert_eq!(pixel(&e, r, 32, 18), [255, 255, 255, 255]);
    }

    #[test]
    fn le_shader_de_materiau_modifie_la_surface() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let s = objet_emissif(&mut g, [0.0; 3], [1.0, 0.0, 0.0, 1.0]);
        param(&mut g, s, "shader", ParamValue::Texte("fn materiau(s: Surface) -> Surface {\n    var t = s;\n    t.emission = vec3<f32>(0.0, 0.0, 1.0);\n    return t;\n}".into()));
        let r = rendu(&mut g);
        param(&mut g, r, "fond", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]));
        lier(&mut g, s, r, "objet1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.erreur(r), None);
        assert_eq!(pixel(&e, r, 32, 18), [0, 0, 255, 255]);

        // Un shader invalide est signalé par le nœud, qui garde son image.
        param(&mut g, s, "shader", ParamValue::Texte("fn materiau(s: Surface) -> Surface {\n    return inconnue;\n}".into()));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        let message = e.erreur(r).expect("erreur de shader").to_string();
        assert!(message.contains("inconnue") && message.contains("wgsl:2:"), "{message}");
        assert_eq!(pixel(&e, r, 32, 18), [0, 0, 255, 255]);
    }

    #[test]
    fn la_texture_de_couleur_et_celle_de_deplacement_agissent() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let s = ajouter(&mut g, "geometrie.sphere");
        let m = ajouter(&mut g, "geometrie.materiau");
        lier(&mut g, s, m, "geometrie");
        param(&mut g, m, "emission_intensite", ParamValue::Float(1.0));
        param(&mut g, m, "couleur", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]));
        let tex = ajouter(&mut g, "texture.couleur");
        param(&mut g, tex, "couleur", ParamValue::Couleur([0.0, 1.0, 0.0, 1.0]));
        lier(&mut g, tex, m, "emission");
        let r = rendu(&mut g);
        param(&mut g, r, "fond", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]));
        lier(&mut g, m, r, "objet1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.erreur(r), None);
        assert_eq!(pixel(&e, r, 32, 18), [0, 255, 0, 255], "la texture d'émission teinte l'émission");
        let couvert = |e: &Engine| e.read_rgba8(r).unwrap().pixels().filter(|p| p.0[1] > 128).count();
        let avant = couvert(&e);

        // Une texture blanche gonfle la sphère de 0,8 unité le long des normales.
        let blanc = ajouter(&mut g, "texture.couleur");
        param(&mut g, blanc, "couleur", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0]));
        lier(&mut g, blanc, m, "deplacement");
        param(&mut g, m, "deplacement", ParamValue::Float(0.8));
        e.evaluate(g.graph(), 0.1, &[r]).unwrap();
        assert_eq!(e.erreur(r), None);
        assert!(couvert(&e) > avant * 3 / 2, "la sphère déplacée doit couvrir plus de pixels ({avant} puis {})", couvert(&e));
    }

    #[test]
    fn l_environnement_et_le_brouillard_colorent_le_fond_et_les_objets() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let ciel = ajouter(&mut g, "texture.couleur");
        param(&mut g, ciel, "couleur", ParamValue::Couleur([0.0, 1.0, 0.0, 1.0]));
        let r = rendu(&mut g);
        g.apply(projekt_graph::Command::Connect { from: (ciel, "sortie".into()), to: (r, "environnement".into()) }).unwrap();
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.erreur(r), None);
        assert_eq!(pixel(&e, r, 3, 3), [0, 255, 0, 255]);
        assert_eq!(pixel(&e, r, 60, 30), [0, 255, 0, 255]);

        // Brouillard épais : un objet lointain se fond dans la couleur du brouillard.
        let mut g = History::new(Graph::new());
        let s = objet_emissif(&mut g, [0.0; 3], [1.0, 0.0, 0.0, 1.0]);
        let r = rendu(&mut g);
        lier(&mut g, s, r, "objet1");
        param(&mut g, r, "brouillard", ParamValue::Float(5.0));
        param(&mut g, r, "brouillard_couleur", ParamValue::Couleur([0.0, 0.0, 1.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        let p = pixel(&e, r, 32, 18);
        assert!(p[0] < 5 && p[2] > 250, "{p:?}");
    }

    #[test]
    fn les_materiaux_et_lumieres_traversent_transformation_et_instances() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let s = ajouter(&mut g, "geometrie.sphere");
        let m = ajouter(&mut g, "geometrie.materiau");
        lier(&mut g, s, m, "geometrie");
        let t = ajouter(&mut g, "geometrie.transformation");
        lier(&mut g, m, t, "entree");
        e.evaluate(g.graph(), 0.0, &[t]).unwrap();
        assert!(e.geometrie(t).unwrap().materiau.is_some(), "la transformation garde le matériau");
    }

    /// Mesure de cadence (1080p) : `cargo test -p projekt-engine mesure_cadence -- --ignored --nocapture`.
    #[test]
    #[ignore = "mesure, pas une vérification"]
    fn mesure_cadence() {
        let Some(e) = moteur() else { return };
        let (device, queue) = (e.device(), e.queue());
        let mut g = History::new(Graph::new());
        let r = ajouter(&mut g, "texture.rendu3d");
        let noeud = g.graph().node(r).unwrap().clone();
        let def = projekt_graph::registry().get("texture.rendu3d");
        let sortie = crate::creer_texture(device, 1920, 1080, FormatTexture::Rgba16Float, "mesure");
        let maillage = Rc::new(crate::geometrie::sphere(0.4, 32, 16));
        let lumieres = [Lumiere {
            genre: GenreLumiere::Directionnelle,
            couleur: [1.0; 3],
            direction: [-0.4, -0.7, -0.6],
            position: [0.0; 3],
            portee: 1.0,
        }];
        let camera = Camera::orbite([0.0; 3], 16.0, 20.0, 25.0, 45.0, 1920.0 / 1080.0);
        // (nom, nombre d'objets, instances par objet)
        for (qualite, echantillons, halo) in [("MSAA x4 + halo", 4, 0.6), ("MSAA x4", 4, 0.0), ("sans MSAA ni halo", 1, 0.0), ("MSAA x4 + halo", 4, 0.6)] {
        for (nom, objets, par_objet) in [
            ("1 objet, 1 instance", 1usize, 1usize),
            ("50 objets, 50 instances", 50, 1),
            ("1 objet, 1 000 instances", 1, 1000),
            ("50 objets, 1 000 instances", 50, 20),
        ] {
            let geometries: Vec<Rc<Geometrie>> = (0..objets)
                .map(|o| {
                    let instances = (0..par_objet)
                        .map(|k| {
                            let i = o * par_objet + k;
                            let a = i as f32 * 2.399_963;
                            let rayon = 1.0 + 7.0 * ((i as f32 + 1.0) / (objets * par_objet) as f32).sqrt();
                            crate::geometrie::Instance {
                                matrice: crate::geometrie::translation([rayon * a.cos(), (i % 7) as f32 * 0.3 - 1.0, rayon * a.sin()]),
                                couleur: [1.0; 4],
                            }
                        })
                        .collect();
                    let g = Geometrie::avec_instances(maillage.clone(), instances);
                    Rc::new(g.avec_materiau(Materiau {
                        couleur: [0.2 + 0.8 * (o % 5) as f32 / 4.0, 0.6, 0.9 - 0.7 * (o % 3) as f32 / 2.0, 1.0],
                        emission: if o % 10 == 0 { [0.8, 0.5, 0.1] } else { [0.0; 3] },
                        ..Default::default()
                    }))
                })
                .collect();
            let mut rendu = Rendu3d::default();
            let reglages = Reglages {
                profondeur: true,
                fond: [0.0, 0.0, 0.0, 1.0],
                environnement: 1.0,
                brouillard: [0.0; 4],
                halo,
                halo_rayon: 16.0,
                echantillons,
                eclairage_defaut: false,
            };
            let mut ressources = crate::operateur::Ressources::new(device);
            let mut image = |rendu: &mut Rendu3d| {
                let entrees = Default::default();
                let etats = Default::default();
                let attente = Default::default();
                let mut enc = device.create_command_encoder(&Default::default());
                {
                    let mut ctx = Contexte {
                        device,
                        queue,
                        encodeur: &mut enc,
                        noeud: r,
                        params: Params::new(&noeud, def),
                        temps: 0.0,
                        dt: 0.0,
                        sortie: Some(&sortie),
                        resolution_projet: [1920, 1080],
                        dossier_projet: None,
                        ableton: None,
                        entrees: &entrees,
                        etats: &etats,
                        en_attente: &attente,
                        ressources: &mut ressources,
                    };
                    rendu.rendre(&mut ctx, &geometries, &lumieres, &camera, &reglages).expect("rendu");
                }
                queue.submit(Some(enc.finish()));
                device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            };
            // Chauffe d'une demi-seconde (les fréquences du GPU montent), puis médiane de
            // cinq fenêtres de 30 images (la meilleure approche la cadence GPU libre ; la médiane
            // inclut les autres processus qui partagent le GPU).
            let chauffe = std::time::Instant::now();
            while chauffe.elapsed().as_millis() < 500 {
                image(&mut rendu);
            }
            let mut fenetres: Vec<f64> = (0..5)
                .map(|_| {
                    let debut = std::time::Instant::now();
                    for _ in 0..30 {
                        image(&mut rendu);
                    }
                    debut.elapsed().as_secs_f64() * 1000.0 / 30.0
                })
                .collect();
            fenetres.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let (ms, meilleur) = (fenetres[2], fenetres[0]);
            eprintln!("CADENCE 1080p {qualite}, {nom} : meilleure fenêtre {meilleur:.2} ms, médiane {ms:.2} ms ({:.0} images/s)", 1000.0 / meilleur);
        }
        }
    }
}
