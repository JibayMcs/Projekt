//! Briques communes aux nœuds Géométrie (ce fichier ne déclare aucun opérateur) :
//! - [`Producteur`] et [`NoeudGeometrie`] : un nœud Géométrie ne code que le calcul de sa
//!   géométrie ; le recalcul n'a lieu que si ses paramètres, ses entrées ou [`Producteur::cle`]
//!   changent (les nœuds en aval ne sont donc pas recalculés à chaque image) ;
//! - l'aperçu : la géométrie dessinée en ombré ou en fil de fer, en rotation lente, cadrée
//!   sur sa sphère englobante, dans la texture de sortie `apercu` du nœud.

use std::rc::Rc;

use crate::etat_gpu::EtatGpu;
use crate::geometrie::Geometrie;
use crate::liaisons::{Liaison, TypeLiaison};
use crate::rendu3d::{Camera, Cible3d, ConfigRendu3d, Dessin, DispositionSommets};
use crate::{Contexte, Operateur, Params, Resultat, TextureNoeud};

/// Le calcul propre à un nœud Géométrie.
pub(crate) trait Producteur: Default + 'static {
    /// Ports d'entrée Geometrie du nœud (leur changement déclenche le recalcul).
    const ENTREES: &'static [&'static str] = &[];

    /// Calcule la géométrie. Une entrée Geometrie reliée mais encore sans géométrie (nœud en
    /// amont en erreur) se lit par `ctx.geometrie(port)`, `None` alors.
    fn produire(&mut self, ctx: &Contexte<'_>) -> Result<Geometrie, String>;

    /// Valeur qui force le recalcul quand elle change, en plus des paramètres et des entrées
    /// (le temps d'un nœud animé, la date d'un fichier...).
    fn cle(&self, _ctx: &Contexte<'_>) -> u64 {
        0
    }
}

/// Opérateur d'un nœud Géométrie : calcul en cache d'un [`Producteur`] et aperçu.
pub(crate) struct NoeudGeometrie<P: Producteur> {
    producteur: P,
    /// Dernier calcul réussi : clé, entrées (gardées vivantes pour que `Rc::ptr_eq` soit fiable)
    /// et résultat.
    dernier: Option<(u64, u64, Vec<Option<Rc<Geometrie>>>, Rc<Geometrie>)>,
    apercu: Apercu,
    sortie: Option<TextureNoeud>,
}

impl<P: Producteur> Default for NoeudGeometrie<P> {
    fn default() -> Self {
        Self { producteur: P::default(), dernier: None, apercu: Apercu::default(), sortie: None }
    }
}

impl<P: Producteur> Operateur for NoeudGeometrie<P> {
    /// L'aperçu tourne : le nœud est redessiné à chaque image (le calcul de la géométrie,
    /// lui, est en cache tant que rien n'a changé).
    fn temporel(&self, _params: &Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let entrees: Vec<Option<Rc<Geometrie>>> = P::ENTREES.iter().map(|p| ctx.geometrie(p).cloned()).collect();
        let (params, cle) = (ctx.params.empreinte(), self.producteur.cle(ctx));
        let a_jour = self.dernier.as_ref().is_some_and(|(p, k, e, _)| {
            *p == params
                && *k == cle
                && e.len() == entrees.len()
                && e.iter().zip(&entrees).all(|(a, b)| match (a, b) {
                    (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                })
        });
        let recalcule = !a_jour;
        if recalcule {
            self.dernier = None;
            let g = Rc::new(self.producteur.produire(ctx)?);
            self.dernier = Some((params, cle, entrees, g));
        }
        let g = self.dernier.as_ref().map(|d| d.3.clone()).expect("géométrie calculée");
        let sortie = ctx.texture_sortie()?;
        self.apercu.dessiner(ctx, &g, sortie)?;
        self.sortie = Some(sortie.clone());
        Ok(if recalcule { Resultat::Geometrie(g) } else { Resultat::Inchange })
    }

    fn info(&self) -> Option<String> {
        let (_, _, _, g) = self.dernier.as_ref()?;
        let copies = if g.nb_instances() == 1 { String::new() } else { format!(", {} instances", g.nb_instances()) };
        Some(format!("{} sommets, {} triangles{copies}", g.nb_sommets(), g.maillage.nb_triangles()))
    }

    fn textures_secondaires(&self) -> Vec<(String, TextureNoeud)> {
        self.sortie.iter().map(|t| ("apercu".to_string(), t.clone())).collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Aperçu

const SHADER: &str = r#"
struct U {
    vp: mat4x4<f32>,
    // p = (1 si le maillage a une texture, 1 pour le fil de fer, 0, 0)
    p: vec4<f32>,
    lumiere: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var smp: sampler;

struct S {
    @builtin(position) pos: vec4<f32>,
    @location(0) n: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) c: vec4<f32>,
};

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
    let nn = n.x * cross(m1.xyz, m2.xyz) + n.y * cross(m2.xyz, m0.xyz) + n.z * cross(m0.xyz, m1.xyz);
    return S(u.vp * (m * vec4<f32>(p, 1.0)), nn, uv, c);
}

@fragment
fn fs(i: S) -> @location(0) vec4<f32> {
    var base = i.c;
    if u.p.x > 0.5 {
        base = base * textureSampleLevel(tex, smp, i.uv, 0.0);
    }
    if u.p.y > 0.5 {
        return vec4<f32>(base.rgb, 1.0);
    }
    let lumiere = normalize(u.lumiere.xyz);
    let d = abs(dot(normalize(i.n), lumiere));
    return vec4<f32>(base.rgb * (0.25 + 0.75 * d), 1.0);
}
"#;

#[derive(Default)]
struct Apercu {
    etat: EtatGpu,
}

impl Apercu {
    fn dessiner(&mut self, ctx: &mut Contexte<'_>, g: &Geometrie, sortie: &TextureNoeud) -> Result<(), String> {
        let fond = [0.07, 0.08, 0.10, 1.0];
        if g.instances.is_empty() || g.maillage.indices.is_empty() {
            ctx.effacer(&sortie.vue, fond);
            return Ok(());
        }
        let device = ctx.device;
        let fil = ctx.params.entier("apercu_mode") == 1;
        let mut config = ConfigRendu3d::new(ctx.format_sortie());
        if fil {
            config.topologie = wgpu::PrimitiveTopology::LineList;
        }
        config.liaisons = vec![TypeLiaison::Uniforme, TypeLiaison::TextureFiltrable, TypeLiaison::Echantillonneur];
        config.dispositions = vec![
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
        let cle = if fil { "geometrie.apercu.fil" } else { "geometrie.apercu.ombre" };
        let pipeline = ctx.pipeline_3d(cle, &config, || SHADER.to_string())?;

        // Cadrage sur la sphère englobante de toutes les instances, en orbite lente.
        let (centre, rayon) = g.sphere_englobante().unwrap_or(([0.0; 3], 1.0));
        let rayon = rayon.max(1e-3);
        let champ = 40.0f32;
        let distance = rayon / (champ.to_radians() / 2.0).sin() * 1.1;
        let aspect = sortie.largeur as f32 / sortie.hauteur.max(1) as f32;
        let mut camera = Camera::orbite(centre, distance, ctx.temps * 25.0, 22.0, champ, aspect);
        camera.proche = (distance * 0.02).max(1e-4);
        camera.loin = distance + rayon * 3.0 + 1.0;
        let vp = camera.vue_projection();

        let texture = g.maillage.vue_texture(device, ctx.queue);
        let mut uniformes: Vec<f32> = vp.iter().flatten().copied().collect();
        uniformes.extend([if texture.is_some() { 1.0 } else { 0.0 }, if fil { 1.0 } else { 0.0 }, 0.0, 0.0]);
        uniformes.extend([0.4, 0.8, 0.5, 0.0]);
        let vue_texture = texture.cloned().unwrap_or_else(|| ctx.vue_ou_vide(""));
        let echantillonneur = ctx.sampler().clone();

        let tampons = g.maillage.tampons(device);
        let instances = g.tampon_instances(device);
        let (indices, nombre) = if fil { (&tampons.aretes, tampons.nb_aretes) } else { (&tampons.indices, tampons.nb_indices) };
        let (prof, _) = self.etat.profondeur(device, "profondeur", sortie.largeur, sortie.hauteur);
        ctx.dessiner_3d(
            &pipeline,
            &Cible3d { couleur: &sortie.vue, profondeur: Some(&prof.vue), fond },
            &[Liaison::Uniforme(bytemuck::cast_slice(&uniformes)), Liaison::Texture(&vue_texture), Liaison::Echantillonneur(&echantillonneur)],
            &Dessin {
                sommets: &[&tampons.sommets, instances],
                indices: Some((indices, nombre)),
                nb_sommets: 0,
                nb_instances: g.instances.len() as u32,
            },
        );
        Ok(())
    }
}

/// Lecture des paramètres numériques des primitives : un entier de plage connue.
pub(crate) fn entier_non_negatif(params: &Params<'_>, id: &str) -> u32 {
    params.entier(id).max(0) as u32
}

#[cfg(test)]
pub(crate) mod tests {
    use projekt_graph::{Graph, History, NodeId};

    /// Lit les pixels de l'aperçu d'un nœud et dit s'ils ne sont pas tous du fond.
    pub(crate) fn apercu_dessine(e: &crate::Engine, n: NodeId) -> bool {
        let img = e.read_rgba8(n).expect("lecture de l'aperçu");
        let fond = *img.get_pixel(0, 0);
        img.pixels().any(|p| p != &fond)
    }

    pub(crate) fn nouveau() -> History {
        History::new(Graph::new())
    }
}
