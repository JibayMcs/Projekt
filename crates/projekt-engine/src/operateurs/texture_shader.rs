//! `texture.shader` : shader WGSL écrit par l'utilisateur, compilé à chaque modification
//! du code. Un code invalide n'arrête pas le rendu : l'erreur est portée par le nœud, qui
//! garde sa dernière image valide.

use crate::plein_ecran::entete;
use crate::{Contexte, Operateur, Params, PipelinePleinEcran, Resultat, Uniformes, operateur};

/// Préambule du nœud shader, ajouté APRÈS le code de l'utilisateur : ainsi les numéros
/// de ligne rapportés par naga sont ceux du code saisi.
///
/// Contrat du code utilisateur :
/// - il définit `fn image(uv: vec2<f32>, t: f32) -> vec4<f32>` (`uv` a son origine en haut à
///   gauche), comme le code par défaut du registre ; l'ancien `fn effet(uv)` reste accepté
///   via [`ADAPTATEUR_EFFET`] ;
/// - `t` est le temps en secondes, c'est `u.q.x` ; le préambule le transmet à chaque image ;
/// - `p1`..`p8` sont les paramètres du nœud (`u.p.x`..`u.p.w`, puis `u.r.x`..`u.r.w`), `c1` et
///   `c2` ses deux couleurs RGBA (`u.s`, `u.t`), `a` et `b` les entrées,
///   `smp` le sampler et `echantillon(tex, uv)` lit une texture ;
/// - `u` (uniformes) est visible du code : y lire le temps par `u.q` est reconnu comme
///   une dépendance temporelle (voir [`utilise_le_temps`]).
const PREAMBULE_SHADER: &str = r#"
var<private> p1: f32;
var<private> p2: f32;
var<private> p3: f32;
var<private> p4: f32;
var<private> p5: f32;
var<private> p6: f32;
var<private> p7: f32;
var<private> p8: f32;
var<private> c1: vec4<f32>;
var<private> c2: vec4<f32>;

fn echantillon(tex: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(tex, smp, uv, 0.0);
}

@fragment
fn fs(in: SortieSommet) -> @location(0) vec4<f32> {
    p1 = u.p.x;
    p2 = u.p.y;
    p3 = u.p.z;
    p4 = u.p.w;
    p5 = u.r.x;
    p6 = u.r.y;
    p7 = u.r.z;
    p8 = u.r.w;
    c1 = u.s;
    c2 = u.t;
    return image(in.uv, u.q.x);
}
"#;

/// Compatibilité : les projets enregistrés avant le contrat `fn image(uv, t)` portent encore
/// l'ancien code par défaut du registre (`fn effet(uv)`) ; cet adaptateur le relaie.
const ADAPTATEUR_EFFET: &str = r#"
fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return effet(uv); }
"#;

const ENTREES: &[&str] = &["a", "b"];

/// Assemble le module complet d'un nœud shader.
fn source_shader(code_utilisateur: &str) -> String {
    let mut s = String::with_capacity(code_utilisateur.len() + 1500);
    s.push_str(code_utilisateur);
    s.push('\n');
    if !code_utilisateur.contains("fn image") && code_utilisateur.contains("fn effet") {
        s.push_str(ADAPTATEUR_EFFET);
    }
    s.push_str(&entete(ENTREES));
    s.push_str(PREAMBULE_SHADER);
    s
}

/// Vrai si le code lit le temps, donc doit être recalculé à chaque image : le paramètre `t`
/// (hors de la signature) ou `u.q` (`u.q.x` compris). Les jetons sont des mots séparés par
/// tout caractère qui n'est ni lettre, ni chiffre, ni `_` ni `.`.
fn utilise_le_temps(code: &str) -> bool {
    let sans_signature = code.replace("t: f32", "");
    let mut mot = String::new();
    let mut trouve = false;
    for c in sans_signature.chars().chain(std::iter::once(' ')) {
        if c.is_alphanumeric() || c == '_' || c == '.' {
            mot.push(c);
        } else {
            if mot == "t" || mot == "u.q" || mot.starts_with("u.q.") {
                trouve = true;
            }
            mot.clear();
        }
    }
    trouve
}

#[derive(Default)]
struct Shader {
    /// Code et format déjà tentés (réussis ou non) : on ne compile qu'à la modification.
    tente: Option<(String, wgpu::TextureFormat)>,
    /// Résultat de la dernière compilation (le pipeline est propre au nœud : code utilisateur).
    compile: Option<Result<PipelinePleinEcran, String>>,
}

impl Operateur for Shader {
    fn temporel(&self, params: &Params<'_>) -> bool {
        utilise_le_temps(&params.texte("code"))
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let code = ctx.params.texte("code");
        let format = ctx.format_sortie();
        if self.tente.as_ref().is_none_or(|(c, f)| *c != code || *f != format) {
            self.compile = Some(PipelinePleinEcran::compiler(
                ctx.device,
                "projekt.shader_utilisateur",
                &source_shader(&code),
                ENTREES.len(),
                format,
            ));
            self.tente = Some((code, format));
        }
        // Code en erreur : rien n'est redessiné, la dernière image valide reste.
        let pipeline = match self.compile.as_ref() {
            Some(Ok(p)) => p,
            Some(Err(e)) => return Err(e.clone()),
            None => return Ok(Resultat::Inchange),
        };
        let p = |n: &str| ctx.params.float(n);
        let u = Uniformes {
            p: [p("p1"), p("p2"), p("p3"), p("p4")],
            q: [ctx.temps, 0.0, 0.0, 0.0],
            r: [p("p5"), p("p6"), p("p7"), p("p8")],
            s: ctx.params.couleur("c1"),
            t: ctx.params.couleur("c2"),
            globales: [ctx.temps, sortie.largeur as f32, sortie.hauteur as f32, ctx.dt],
            ..Default::default()
        };
        let (va, vb) = (ctx.vue_ou_vide("a"), ctx.vue_ou_vide("b"));
        ctx.dessiner(pipeline, &sortie.vue, &u, &[&va, &vb]);
        Ok(Resultat::Image)
    }
}

operateur!("texture.shader", Shader);

#[cfg(test)]
mod tests {
    use super::utilise_le_temps;

    #[test]
    fn le_temps_est_detecte_par_t_ou_u_q() {
        assert!(utilise_le_temps("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(t); }"));
        assert!(utilise_le_temps("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(u.q.x); }"));
        assert!(utilise_le_temps("fn image(uv: vec2<f32>, x: f32) -> vec4<f32> { return vec4<f32>(u.q); }"));
        assert!(!utilise_le_temps("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(uv, 0.0, 1.0); }"));
        assert!(!utilise_le_temps("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(u.p.x); }"));
    }
}
