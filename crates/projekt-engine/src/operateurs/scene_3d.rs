//! Briques communes aux nœuds 3D (`texture.relief3d`, `texture.lidar`) : l'en-tête WGSL (le
//! tampon d'uniformes, la grille de sommets, la surface déplacée par la luminance, les
//! normales), la caméra (entrée `camera` si reliée, sinon paramètres) et la construction du
//! tampon d'uniformes. Ce fichier ne déclare aucun opérateur.

use crate::Contexte;
use crate::liaisons::TypeLiaison;
use crate::rendu3d::{Camera, Mat4};

/// Nombre de vec4 qui suivent la matrice dans le tampon d'uniformes (voir [`EN_TETE`]).
pub(crate) const CHAMPS: usize = 7;

/// Liaisons de groupe 0 des nœuds 3D : uniformes, profondeur, couleur, échantillonneur.
pub(crate) const LIAISONS: [TypeLiaison; 4] = [
    TypeLiaison::Uniforme,
    TypeLiaison::TextureFiltrable,
    TypeLiaison::TextureFiltrable,
    TypeLiaison::Echantillonneur,
];

/// En-tête WGSL commun. `u.vp` est la matrice vue-projection ; les vec4 suivants (`a` à `loin`)
/// sont remplis par chaque nœud, dans l'ordre des [`CHAMPS`] (voir le commentaire de chaque
/// champ). La profondeur (luminance de `prof`) déplace la surface, `coul` la texture.
pub(crate) const EN_TETE: &str = r#"
struct U {
    vp: mat4x4<f32>,
    // a = (colonnes, lignes de la grille, relief, taille)
    a: vec4<f32>,
    // b = (forme : 0 plan, 1 sphère ; mode ; taille du point en pixels ; temps en secondes)
    b: vec4<f32>,
    // c = (largeur, hauteur de la sortie en pixels ; bruit de mesure ; vitesse du balayage)
    c: vec4<f32>,
    // d = (persistance en secondes ; source de couleur : 0 profondeur, 1 texture)
    d: vec4<f32>,
    fond: vec4<f32>,
    proche: vec4<f32>,
    loin: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var prof: texture_2d<f32>;
@group(0) @binding(2) var coul: texture_2d<f32>;
@group(0) @binding(3) var smp: sampler;

const PI: f32 = 3.141592653589793;

fn luminance(c: vec4<f32>) -> f32 {
    return dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}

/// Coordonnée d'image pour le point uv de la surface. Sur la sphère, la longitude fait le tour
/// de l'image : une image non bouclée (vidéo, bruit) aurait un bord gauche et un bord droit
/// différents, d'où une couture verticale. On lit donc l'image en miroir triangulaire
/// (0 → 1 → 0 sur un tour) : la coordonnée vaut 0 en uv.x = 0 comme en uv.x = 1, et la
/// densité de texels reste constante. Le plan garde l'image telle quelle.
fn coord_image(uv: vec2<f32>) -> vec2<f32> {
    if u.b.x < 0.5 {
        return uv;
    }
    return vec2<f32>(1.0 - abs(2.0 * uv.x - 1.0), uv.y);
}

/// Hauteur relative (0 à 1) de la surface au point uv.
fn hauteur(uv: vec2<f32>) -> f32 {
    return luminance(textureSampleLevel(prof, smp, coord_image(uv), 0.0));
}

/// Point de la surface pour la coordonnée uv (origine en haut à gauche de l'image). Le plan
/// est posé sur XZ, la profondeur suit Y ; la sphère suit la latitude et la longitude de uv,
/// et la luminance gonfle son rayon.
fn position(uv: vec2<f32>) -> vec3<f32> {
    let h = hauteur(uv);
    let t = u.a.w;
    if u.b.x < 0.5 {
        return vec3<f32>((uv.x - 0.5) * t, h * u.a.z * t, (uv.y - 0.5) * t);
    }
    let lon = uv.x * 2.0 * PI;
    let lat = (uv.y - 0.5) * PI;
    let r = 0.5 * t * (1.0 + u.a.z * h);
    return vec3<f32>(r * cos(lat) * sin(lon), r * sin(lat), r * cos(lat) * cos(lon));
}

/// Normale de la surface au point uv, par différences finies sur `position`.
fn normale(uv: vec2<f32>) -> vec3<f32> {
    let pas = vec2<f32>(1.0 / max(u.a.x - 1.0, 1.0), 1.0 / max(u.a.y - 1.0, 1.0));
    let p = position(uv);
    let du = position(uv + vec2<f32>(pas.x, 0.0)) - p;
    let dv = position(uv + vec2<f32>(0.0, pas.y)) - p;
    let n = cross(dv, du);
    return select(vec3<f32>(0.0, 1.0, 0.0), normalize(n), length(n) > 0.0);
}

/// Bruit déterministe dans [0, 1) pour une graine.
fn bruit(graine: u32) -> f32 {
    var h = graine;
    h = (h ^ 61u) ^ (h >> 16u);
    h = h * 9u;
    h = h ^ (h >> 4u);
    h = h * 0x27d4eb2du;
    h = h ^ (h >> 15u);
    return f32(h) / 4294967295.0;
}

/// Coin (0 ou 1 sur chaque axe) des six sommets de deux triangles d'une cellule.
fn coin_triangle(c: u32) -> vec2<u32> {
    return vec2<u32>(
        select(0u, 1u, c == 1u || c == 4u || c == 5u),
        select(0u, 1u, c == 2u || c == 3u || c == 5u),
    );
}

/// Extrémité (0 ou 1 sur chaque axe) des huit sommets des quatre arêtes d'une cellule, par paires.
fn coin_arete(c: u32) -> vec2<u32> {
    return vec2<u32>(
        select(0u, 1u, c == 1u || c == 4u || c == 5u || c == 7u),
        select(0u, 1u, c == 3u || c == 5u || c == 6u || c == 7u),
    );
}

/// Coin (-1 ou 1 sur chaque axe) des six sommets d'un carré centré, pour les points.
fn coin_carre(c: u32) -> vec2<f32> {
    let t = coin_triangle(c);
    return vec2<f32>(f32(t.x) * 2.0 - 1.0, f32(t.y) * 2.0 - 1.0);
}
"#;

/// Source complète d'un shader 3D : en-tête commun puis le corps du nœud.
pub(crate) fn source(corps: &str) -> String {
    format!("{EN_TETE}{corps}")
}

/// Caméra du nœud : chaque valeur vient de l'entrée `camera` (canal du même nom) si elle est
/// reliée, sinon du paramètre. La rotation automatique n'ajoute à l'azimut que sans entrée
/// `camera` (la Caméra 3D l'applique elle-même).
pub(crate) fn camera(ctx: &Contexte<'_>, aspect: f32) -> Camera {
    let p = ctx.params;
    let lie = |nom: &str| ctx.canal("camera", nom);
    let azimut = lie("azimut").unwrap_or_else(|| p.float("azimut") + p.float("rotation") * ctx.temps);
    let elevation = lie("elevation").unwrap_or_else(|| p.float("elevation"));
    let distance = lie("distance").unwrap_or_else(|| p.float("distance")).max(0.1);
    let champ = lie("champ").unwrap_or_else(|| p.float("champ")).clamp(5.0, 120.0);
    let cible = [
        lie("cible_x").unwrap_or_else(|| p.float("cible_x")),
        lie("cible_y").unwrap_or_else(|| p.float("cible_y")),
        lie("cible_z").unwrap_or_else(|| p.float("cible_z")),
    ];
    Camera::orbite(cible, distance, azimut, elevation, champ, aspect)
}

/// Nombre de colonnes et de lignes de la grille, bornés à 2..=512.
pub(crate) fn grille(ctx: &Contexte<'_>) -> (u32, u32) {
    let borner = |v: i32| v.clamp(2, 512) as u32;
    (
        borner(ctx.params.entier("grille_largeur")),
        borner(ctx.params.entier("grille_hauteur")),
    )
}

/// Tampon d'uniformes : la matrice (colonnes à la suite), puis les sept vec4 de [`CHAMPS`].
pub(crate) fn tampon(vp: &Mat4, champs: &[[f32; 4]; CHAMPS]) -> Vec<f32> {
    let mut t: Vec<f32> = vp.iter().flatten().copied().collect();
    for c in champs {
        t.extend_from_slice(c);
    }
    t
}
