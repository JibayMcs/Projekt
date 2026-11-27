//! Sources WGSL du moteur : en-tête commun, opérateurs intégrés et préambule du nœud shader.

/// Déclarations communes à tous les opérateurs : uniformes, sampler, textures a et b,
/// sommet plein écran (un seul triangle). `uv` a son origine en haut à gauche.
pub const COMMUN: &str = r#"
struct Uniformes { p: vec4<f32>, q: vec4<f32> };
@group(0) @binding(0) var<uniform> u: Uniformes;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var a: texture_2d<f32>;
@group(0) @binding(3) var b: texture_2d<f32>;

struct SortieSommet { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs(@builtin(vertex_index) i: u32) -> SortieSommet {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: SortieSommet;
    o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x, 1.0 - xy.y);
    return o;
}
"#;

/// Bruit de valeur 3D (x, y, temps) : p = (échelle, temps animé, graine, 0).
pub const BRUIT: &str = r#"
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

/// Mélange de a et b : p.x = facteur.
pub const MIX: &str = r#"
@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    let ca = textureSampleLevel(a, smp, in.uv, 0.0);
    let cb = textureSampleLevel(b, smp, in.uv, 0.0);
    return mix(ca, cb, u.p.x);
}
"#;

/// Préambule du nœud shader, ajouté APRÈS le code de l'utilisateur : ainsi les numéros
/// de ligne rapportés par naga sont ceux du code saisi. Le code définit
/// `fn image(uv: vec2<f32>, t: f32) -> vec4<f32>` et dispose de `p1`..`p4`, des textures
/// `a` et `b`, de `smp` et de `echantillon(tex, uv)`.
pub const PREAMBULE_SHADER: &str = r#"
var<private> p1: f32;
var<private> p2: f32;
var<private> p3: f32;
var<private> p4: f32;

fn echantillon(tex: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(tex, smp, uv, 0.0);
}

@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    p1 = u.p.x;
    p2 = u.p.y;
    p3 = u.p.z;
    p4 = u.p.w;
    return image(in.uv, u.q.x);
}
"#;

/// Adaptateur pour l'ancien code par défaut du registre (`fn effet(uv)`).
pub const ADAPTATEUR_EFFET: &str = r#"
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return effet(uv); }
"#;

/// Assemble le module complet d'un nœud shader.
pub fn source_shader(code_utilisateur: &str) -> String {
    let mut s = String::with_capacity(code_utilisateur.len() + 1500);
    s.push_str(code_utilisateur);
    s.push('\n');
    if !code_utilisateur.contains("fn image") && code_utilisateur.contains("fn effet") {
        s.push_str(ADAPTATEUR_EFFET);
    }
    s.push_str(COMMUN);
    s.push_str(PREAMBULE_SHADER);
    s
}

/// Vrai si le code utilise le temps `t` (hors de la signature), donc doit être
/// recalculé à chaque image.
pub fn utilise_le_temps(code: &str) -> bool {
    let sans_signature = code.replace("t: f32", "");
    let mut mot = String::new();
    let mut trouve = false;
    for c in sans_signature.chars().chain(std::iter::once(' ')) {
        if c.is_alphanumeric() || c == '_' {
            mot.push(c);
        } else {
            if mot == "t" {
                trouve = true;
            }
            mot.clear();
        }
    }
    trouve
}
