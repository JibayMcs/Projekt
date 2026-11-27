//! `texture.glsl` : fragment GLSL 450 écrit par l'utilisateur, traduit en WGSL par naga
//! (frontend `glsl-in`), puis compilé comme `texture.shader`. Même contrat : un code
//! invalide n'arrête pas le rendu, l'erreur est portée par le nœud, qui garde sa dernière
//! image valide. Les erreurs de naga sont ramenées aux lignes du code saisi.
//!
//! Contrat du code utilisateur :
//! - `vec4 image(vec2 uv, float t)` (`uv` a son origine en haut à gauche, `t` le temps en
//!   secondes), ou style Shadertoy `void mainImage(out vec4 fragColor, in vec2 fragCoord)`
//!   (`fragCoord` en pixels, origine en bas à gauche) ;
//! - alias : `p1`..`p8` (paramètres du nœud), `c1` et `c2` (ses deux couleurs, vec4), `iTime`, `iResolution` (vec3), `iDt` (secondes depuis l'image précédente), `iChannel0`
//!   et `iChannel1` (les entrées `a` et `b`, à utiliser avec `texture(iChannel0, uv)`) ;
//! - `texture(sampler2D(a, smp), uv)` reste possible pour écrire l'accès explicitement.

use naga::ShaderStage;
use naga::back::wgsl::{WriterFlags, write_string};
use naga::front::glsl::{Frontend, Options};
use naga::valid::{Capabilities, ValidationFlags, Validator};

use crate::plein_ecran::entete;
use crate::{Contexte, Operateur, Params, PipelinePleinEcran, Resultat, Uniformes, operateur};

const ENTREES: &[&str] = &["a", "b"];

/// En-tête GLSL, ajouté AVANT le code utilisateur. Ses lignes sont retirées des numéros
/// rapportés : la ligne 1 du code saisi est celle qui suit cet en-tête.
const PREAMBULE: &str = "\
#version 450
layout(set = 0, binding = 0) uniform Uniformes { vec4 p; vec4 q; vec4 r; vec4 globales; vec4 s; vec4 t; } u;
layout(set = 0, binding = 1) uniform sampler smp;
layout(set = 0, binding = 2) uniform texture2D a;
layout(set = 0, binding = 3) uniform texture2D b;
layout(location = 0) in vec2 uv_ecran;
layout(location = 0) out vec4 couleur_ecran;
#define p1 (u.p.x)
#define p2 (u.p.y)
#define p3 (u.p.z)
#define p4 (u.p.w)
#define p5 (u.r.x)
#define p6 (u.r.y)
#define p7 (u.r.z)
#define p8 (u.r.w)
#define c1 (u.s)
#define c2 (u.t)
#define iTime (u.globales.x)
#define iResolution vec3(u.globales.y, u.globales.z, 1.0)
#define iDt (u.globales.w)
#define iChannel0 sampler2D(a, smp)
#define iChannel1 sampler2D(b, smp)
";

/// Point d'entrée ajouté APRÈS le code utilisateur, selon la fonction qu'il définit.
const FIN_IMAGE: &str = "
void main() {
    couleur_ecran = image(uv_ecran, iTime);
}
";

const FIN_MAIN_IMAGE: &str = "
void main() {
    vec4 c = vec4(0.0);
    mainImage(c, vec2(uv_ecran.x, 1.0 - uv_ecran.y) * iResolution.xy);
    couleur_ecran = c;
}
";

/// Traduit le code utilisateur en WGSL. L'erreur est un message avec la ligne du code saisi.
pub(crate) fn traduire(code: &str) -> Result<String, String> {
    let fin = if code.contains("mainImage(") {
        FIN_MAIN_IMAGE
    } else if code.contains("image(") {
        FIN_IMAGE
    } else {
        return Err("fonction absente : écrivez `vec4 image(vec2 uv, float t)` (ou `mainImage`)".into());
    };
    let source = format!("{PREAMBULE}{code}\n{fin}");
    let module = Frontend::default()
        .parse(&Options::from(ShaderStage::Fragment), &source)
        .map_err(|e| erreurs_naga(&e.errors, &source, code))?;
    let info = Validator::new(ValidationFlags::default(), Capabilities::empty())
        .validate(&module)
        .map_err(|e| format!("glsl : {e}"))?;
    write_string(&module, &info, WriterFlags::empty()).map_err(|e| format!("glsl : {e}"))
}

/// Ramène les erreurs de naga (positions en octets dans la source complète) aux lignes du
/// code saisi. Les erreurs situées dans l'en-tête ou après le code le disent.
fn erreurs_naga(erreurs: &[naga::front::glsl::Error], source: &str, code: &str) -> String {
    let lignes_preambule = PREAMBULE.matches('\n').count();
    let lignes_code = code.matches('\n').count() + 1;
    let messages: Vec<String> = erreurs
        .iter()
        .map(|e| {
            let Some(octet) = e.meta.to_range().map(|r| r.start) else {
                return format!("glsl : {}", e.kind);
            };
            let avant = &source[..octet.min(source.len())];
            let ligne = avant.matches('\n').count() + 1;
            let colonne = octet - avant.rfind('\n').map_or(0, |i| i + 1) + 1;
            if ligne > lignes_preambule && ligne <= lignes_preambule + lignes_code {
                format!("glsl:{}:{colonne}: {}", ligne - lignes_preambule, e.kind)
            } else if ligne <= lignes_preambule {
                format!("glsl (en-tête du nœud) : {}", e.kind)
            } else {
                format!("glsl (fin du nœud, fonction `image` ou `mainImage` mal formée) : {}", e.kind)
            }
        })
        .collect();
    messages.join("\n")
}

/// Vrai si le code lit le temps : alias `iTime`, `u.globales`, ou le paramètre `t` de
/// `image` utilisé dans son corps. Recalcul à chaque image dans ces cas.
fn utilise_le_temps(code: &str) -> bool {
    let mots = |s: &str| -> Vec<String> {
        s.split(|c: char| !(c.is_alphanumeric() || c == '_')).map(str::to_string).collect()
    };
    if code.contains("u.globales") || mots(code).iter().any(|m| m == "iTime") {
        return true;
    }
    let Some(debut) = code.find("image(") else { return false };
    let args = &code[debut + "image(".len()..];
    let Some(args) = args.find(')').map(|i| &args[..i]) else { return false };
    let Some(nom) = args.split(',').nth(1).and_then(|a| a.split_whitespace().last()) else { return false };
    let Some(corps) = code[debut..].find('{').map(|i| &code[debut + i..]) else { return false };
    mots(corps).iter().any(|m| m == nom)
}

#[derive(Default)]
struct Glsl {
    /// Code et format déjà tentés (réussis ou non) : on ne traduit qu'à la modification.
    tente: Option<(String, wgpu::TextureFormat)>,
    /// Résultat de la dernière traduction et compilation.
    compile: Option<Result<PipelinePleinEcran, String>>,
}

impl Operateur for Glsl {
    fn temporel(&self, params: &Params<'_>) -> bool {
        utilise_le_temps(&params.texte("code"))
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let code = ctx.params.texte("code");
        let format = ctx.format_sortie();
        if self.tente.as_ref().is_none_or(|(c, f)| *c != code || *f != format) {
            self.compile = Some(traduire(&code).and_then(|wgsl| {
                PipelinePleinEcran::compiler_avec(
                    ctx.device,
                    "projekt.glsl_utilisateur",
                    &entete(ENTREES),
                    &wgsl,
                    "main",
                    ENTREES.len(),
                    format,
                )
            }));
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

operateur!("texture.glsl", Glsl);

#[cfg(test)]
mod tests {
    use super::{traduire, utilise_le_temps};
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    #[test]
    fn le_temps_est_detecte() {
        assert!(utilise_le_temps("vec4 image(vec2 uv, float t) { return vec4(t); }"));
        assert!(utilise_le_temps("vec4 image(vec2 uv, float t) { return vec4(iTime); }"));
        assert!(utilise_le_temps("vec4 image(vec2 uv, float x) { return vec4(x); }"));
        assert!(!utilise_le_temps("vec4 image(vec2 uv, float t) { return vec4(uv, 0.0, 1.0); }"));
        assert!(!utilise_le_temps("vec4 image(vec2 uv, float t) { return vec4(p1); }"));
    }

    #[test]
    fn code_valide_se_traduit_en_wgsl() {
        let wgsl = traduire("vec4 image(vec2 uv, float t) { return vec4(uv, 0.0, 1.0); }").expect("traduction");
        assert!(wgsl.contains("@fragment"), "{wgsl}");
        assert!(wgsl.contains("@location(0)"), "{wgsl}");
    }

    #[test]
    fn erreur_rapportee_a_la_ligne_du_code() {
        let code = "vec4 image(vec2 uv, float t) {\n    return vec4(inconnue, 1.0, 1.0, 1.0);\n}";
        let msg = traduire(code).expect_err("code invalide");
        assert!(msg.contains("glsl:2:"), "ligne 2 attendue : {msg}");
        assert!(msg.contains("inconnue"), "{msg}");
    }

    #[test]
    fn fonction_absente_signalee() {
        let msg = traduire("vec4 autre(vec2 uv) { return vec4(uv, 0.0, 1.0); }").expect_err("absente");
        assert!(msg.contains("image"), "{msg}");
    }

    #[test]
    fn glsl_valide_rend_une_image() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let s = ajouter(&mut g, "texture.glsl");
        param(
            &mut g,
            s,
            "code",
            ParamValue::Texte("vec4 image(vec2 uv, float t) { return vec4(p1, uv.x, 0.0, 1.0); }".into()),
        );
        param(&mut g, s, "p1", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert!(e.erreur(s).is_none(), "{:?}", e.erreur(s));
        let img = e.read_rgba8(s).unwrap();
        // Au bord gauche uv.x vaut environ 0 (centre du pixel) : rouge plein, vert presque nul.
        let c = img.get_pixel(0, 0).0;
        assert!(c[0] == 255 && c[1] < 8 && c[3] == 255, "{c:?}");
    }

    #[test]
    fn glsl_invalide_garde_la_derniere_image_valide() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let s = ajouter(&mut g, "texture.glsl");
        param(&mut g, s, "code", ParamValue::Texte("vec4 image(vec2 uv, float t) { return vec4(0.0, 1.0, 0.0, 1.0); }".into()));
        e.evaluate(g.graph(), 0.0, &[s]).unwrap();
        assert_eq!(e.read_rgba8(s).unwrap().get_pixel(1, 1).0, [0, 255, 0, 255]);

        // Code cassé à la deuxième ligne du code saisi.
        param(
            &mut g,
            s,
            "code",
            ParamValue::Texte("vec4 image(vec2 uv, float t) {\n    return vec4(inconnue, 1.0, 1.0, 1.0);\n}".into()),
        );
        e.evaluate(g.graph(), 0.1, &[s]).expect("le rendu ne s'arrête pas");
        let msg = e.erreur(s).expect("erreur rapportée sur le nœud").to_string();
        assert!(msg.contains("glsl:2:"), "ligne 2 attendue : {msg}");
        assert!(msg.contains("inconnue"), "{msg}");
        assert_eq!(e.read_rgba8(s).unwrap().get_pixel(1, 1).0, [0, 255, 0, 255]);

        // Correction : l'erreur disparaît et l'image change.
        param(&mut g, s, "code", ParamValue::Texte("vec4 image(vec2 uv, float t) { return vec4(1.0, 0.0, 0.0, 1.0); }".into()));
        e.evaluate(g.graph(), 0.2, &[s]).unwrap();
        assert!(e.erreur(s).is_none());
        assert_eq!(e.read_rgba8(s).unwrap().get_pixel(1, 1).0, [255, 0, 0, 255]);
    }
}
