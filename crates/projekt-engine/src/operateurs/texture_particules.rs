//! `texture.particules` : particules GPU dans un tampon de stockage persistant.
//!
//! Deux passes par image :
//! 1. une passe compute fait vieillir et déplacer les particules vivantes (bruit curl animé,
//!    gravité, attraction, traînée, champ de vitesse) et fait renaître les particules mortes
//!    depuis la luminance de la texture `emission` (probabilité selon la luminance, couleur
//!    prise sur l'image) ;
//! 2. un rendu additif dessine un quad par particule vivante (points durs ou sprites doux),
//!    avec taille et fondu selon l'âge.
//!
//! L'état (position, vitesse, âge, durée de vie, couleur) reste dans un tampon de stockage
//! d'une image à l'autre. Un tampon à zéro ne contient que des particules mortes. La capacité
//! est arrondie à une puissance de deux : modifier `nombre` sans changer de palier ne réinitialise
//! pas l'état. Positions et vitesses sont en coordonnées d'image (0 à 1, y vers le bas).

use crate::{
    Cible3d, ConfigRendu3d, Contexte, Dessin, EtatGpu, Liaison, Operateur, Resultat, TypeLiaison, operateur,
};

const OCTETS_PARTICULE: u64 = 32;

const COMMUN: &str = r#"
struct P { pos: vec2<f32>, vel: vec2<f32>, age: f32, vie: f32, rg: u32, ba: u32 };
"#;

const SIMULATION: &str = r#"
@group(0) @binding(0) var<uniform> u: array<vec4<f32>, 8>;
@group(0) @binding(1) var<storage, read_write> ps: array<P>;
@group(0) @binding(2) var emission: texture_2d<f32>;
@group(0) @binding(3) var champ: texture_2d<f32>;

fn pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}
fn alea(base: u32, k: u32) -> f32 {
    return f32(pcg(base + k * 2654435761u) >> 8u) / 16777216.0;
}
fn h3(p: vec3<i32>) -> f32 {
    return f32(pcg((u32(p.x) * 73856093u) ^ (u32(p.y) * 19349663u) ^ (u32(p.z) * 83492791u)) >> 8u) / 16777216.0;
}
fn bruit(p: vec3<f32>) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let a = mix(mix(h3(i), h3(i + vec3<i32>(1, 0, 0)), w.x), mix(h3(i + vec3<i32>(0, 1, 0)), h3(i + vec3<i32>(1, 1, 0)), w.x), w.y);
    let b = mix(mix(h3(i + vec3<i32>(0, 0, 1)), h3(i + vec3<i32>(1, 0, 1)), w.x), mix(h3(i + vec3<i32>(0, 1, 1)), h3(i + vec3<i32>(1, 1, 1)), w.x), w.y);
    return mix(a, b, w.z);
}
fn curl(pos: vec2<f32>, t: f32) -> vec2<f32> {
    let p = vec3<f32>(pos * u[3].y, t * u[3].z);
    let e = 0.1;
    let dx = bruit(p + vec3<f32>(e, 0.0, 0.0)) - bruit(p - vec3<f32>(e, 0.0, 0.0));
    let dy = bruit(p + vec3<f32>(0.0, e, 0.0)) - bruit(p - vec3<f32>(0.0, e, 0.0));
    return vec2<f32>(dy, -dx) / (2.0 * e);
}

// u[0] = (dt, temps, nombre, graine) ; u[1] = (proba d'émission, proba d'explosion, contraste, seuil)
// u[2] = (vie, variation de vie, vitesse, vitesse d'explosion) ; u[3] = (force du bruit, échelle, vitesse, traînée)
// u[4] = (gravité x, gravité y, attracteur x, attracteur y) ; u[5] = (attraction, force du champ, décalage, aspect)
// u[6] = (variation de vitesse, 1, 0, 0)
@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if i >= u32(u[0].z) { return; }
    var p = ps[i];
    let dt = u[0].x;

    if p.age < p.vie {
        p.age += dt;
        if p.age >= p.vie {
            p.age = 0.0;
            p.vie = 0.0;
            ps[i] = p;
            return;
        }
        var a = vec2<f32>(u[4].x, u[4].y);
        let d = vec2<f32>(u[4].z, u[4].w) - p.pos;
        a += d / max(length(d), 0.05) * u[5].x;
        a += curl(p.pos, u[0].y) * u[3].x;
        let cd = vec2<f32>(textureDimensions(champ));
        let c = vec2<i32>(clamp(p.pos, vec2<f32>(0.0), vec2<f32>(0.9999)) * cd);
        if p.pos.x >= 0.0 && p.pos.x < 1.0 && p.pos.y >= 0.0 && p.pos.y < 1.0 {
            a += (textureLoad(champ, c, 0).xy - vec2<f32>(u[5].z)) * u[5].y;
        }
        p.vel += a * dt;
        p.vel *= exp(-u[3].w * dt);
        p.pos += p.vel * dt;
        ps[i] = p;
        return;
    }

    // Particule morte : tentative de naissance.
    let base = pcg(i ^ pcg(bitcast<u32>(u[0].w)));
    let tirage = alea(base, 0u);
    if tirage >= u[1].x + u[1].y { return; }
    let explosion = tirage < u[1].y;
    let uv = vec2<f32>(alea(base, 1u), alea(base, 2u));
    let dim = vec2<f32>(textureDimensions(emission));
    let c = textureLoad(emission, vec2<i32>(min(uv * dim, dim - vec2<f32>(1.0))), 0);
    let lum = dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)) * c.a;
    if lum <= u[1].w { return; }
    let proba = pow(clamp(lum, 0.0, 1.0), u[1].z);
    if alea(base, 3u) >= proba { return; }

    let angle = alea(base, 4u) * 6.2831853;
    var vitesse = u[2].z * (1.0 - u[6].x * alea(base, 5u));
    if explosion { vitesse = u[2].w * (0.5 + 0.5 * alea(base, 5u)); }
    p.pos = uv;
    p.vel = vec2<f32>(cos(angle) / u[5].w, sin(angle)) * vitesse;
    p.age = 0.0;
    p.vie = max(u[2].x * (1.0 - u[2].y * alea(base, 6u)), 0.01);
    let rgb = c.rgb * u[6].y;
    p.rg = pack2x16float(rgb.xy);
    p.ba = pack2x16float(vec2<f32>(rgb.z, 1.0));
    ps[i] = p;
}
"#;

const RENDU: &str = r#"
@group(0) @binding(0) var<uniform> r: array<vec4<f32>, 4>;
@group(0) @binding(1) var<storage, read> ps: array<P>;

struct S { @builtin(position) pos: vec4<f32>, @location(0) q: vec2<f32>, @location(1) c: vec4<f32> };

// r[0] = (nombre, mode, taille début, taille fin) ; r[1] = (fondu entrée, fondu sortie, intensité, 0)
// r[2] = (largeur, hauteur, 0, 0)
@vertex
fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> S {
    var o: S;
    o.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    o.q = vec2<f32>(0.0);
    o.c = vec4<f32>(0.0);
    let p = ps[ii];
    if !(p.age < p.vie) { return o; }
    let t = p.age / p.vie;
    let fade = clamp(t / max(r[1].x, 0.0001), 0.0, 1.0) * clamp((1.0 - t) / max(r[1].y, 0.0001), 0.0, 1.0);
    var taille = mix(r[0].z, r[0].w, t);
    if r[0].y < 0.5 { taille = max(taille, 2.0); }
    var coins = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(-1.0, 1.0),
        vec2<f32>(-1.0, 1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
    );
    let q = coins[vi];
    let centre = vec2<f32>(p.pos.x * 2.0 - 1.0, 1.0 - p.pos.y * 2.0);
    o.pos = vec4<f32>(centre + q * taille / vec2<f32>(r[2].x, r[2].y), 0.0, 1.0);
    o.q = q;
    let rg = unpack2x16float(p.rg);
    let ba = unpack2x16float(p.ba);
    o.c = vec4<f32>(vec3<f32>(rg.x, rg.y, ba.x) * r[1].z * fade, fade);
    return o;
}

@fragment
fn fs(in: S) -> @location(0) vec4<f32> {
    var a = 1.0;
    if r[0].y > 0.5 {
        let d = length(in.q);
        if d >= 1.0 { discard; }
        let k = 1.0 - d;
        a = k * k * (3.0 - 2.0 * k);
    }
    return vec4<f32>(in.c.rgb * a, in.c.a * a);
}
"#;

#[derive(Default)]
pub struct Particules {
    etat: EtatGpu,
    dernier_temps: Option<f32>,
    image: u32,
    explosion_precedente: f32,
}

fn capacite(nombre: u32) -> u32 {
    nombre.clamp(1, 1_000_000).next_power_of_two()
}

impl Operateur for Particules {
    fn temporel(&self, _params: &crate::Params<'_>) -> bool {
        true
    }

    fn evaluer(&mut self, ctx: &mut Contexte<'_>) -> Result<Resultat, String> {
        let sortie = ctx.texture_sortie()?;
        let p = &ctx.params;
        let nombre = p.entier("nombre").clamp(1, 1_000_000) as u32;
        let (largeur, hauteur) = (sortie.largeur as f32, sortie.hauteur as f32);

        let dt = match self.dernier_temps {
            None => 1.0 / 60.0,
            Some(t) => (ctx.temps - t).clamp(0.0, 0.1),
        };
        self.dernier_temps = Some(ctx.temps);
        self.image = self.image.wrapping_add(1);

        let explosion = p.float("explosion");
        let declenchee = self.explosion_precedente < 0.5 && explosion >= 0.5;
        self.explosion_precedente = explosion;

        let nombre_f = nombre as f32;
        let proba = (p.float("taux") * dt / nombre_f).clamp(0.0, 1.0);
        let proba_explosion = if declenchee { (p.entier("explosion_nombre").max(0) as f32 / nombre_f).clamp(0.0, 1.0) } else { 0.0 };
        let graine = f32::from_bits(self.image);
        let sim: [f32; 32] = [
            dt, ctx.temps, nombre_f, graine,
            proba, proba_explosion, p.float("contraste"), p.float("seuil"),
            p.float("vie"), p.float("vie_alea"), p.float("vitesse"), p.float("explosion_vitesse"),
            p.float("bruit_force"), p.float("bruit_echelle"), p.float("bruit_vitesse"), p.float("trainee"),
            p.float("gravite_x"), p.float("gravite_y"), p.float("attracteur_x"), p.float("attracteur_y"),
            p.float("attraction"), p.float("champ_force"), p.float("champ_decalage"), largeur / hauteur,
            p.float("vitesse_alea"), 1.0, 0.0, 0.0,
            0.0, 0.0, 0.0, 0.0,
        ];
        let rendu: [f32; 16] = [
            nombre_f, p.entier("rendu") as f32, p.float("taille_debut"), p.float("taille_fin"),
            p.float("fondu_entree"), p.float("fondu_sortie"), p.float("intensite"), 0.0,
            largeur, hauteur, 0.0, 0.0,
            0.0, 0.0, 0.0, 0.0,
        ];

        let (tampon, _) = self.etat.tampon_stockage(
            ctx.device,
            "particules",
            u64::from(capacite(nombre)) * OCTETS_PARTICULE,
        );

        let pipeline_sim = ctx.pipeline_compute(
            "texture.particules.simulation",
            "main",
            &[
                TypeLiaison::Uniforme,
                TypeLiaison::Stockage { lecture_seule: false },
                TypeLiaison::Texture,
                TypeLiaison::Texture,
            ],
            || format!("{COMMUN}{SIMULATION}"),
        )?;
        let emission = ctx.vue_ou_vide("emission");
        let champ = ctx.vue_ou_vide("champ");
        ctx.calculer(
            &pipeline_sim,
            &[
                Liaison::Uniforme(bytemuck::bytes_of(&sim)),
                Liaison::Stockage(tampon),
                Liaison::Texture(&emission),
                Liaison::Texture(&champ),
            ],
            [nombre.div_ceil(256), 1, 1],
        );

        let mut config = ConfigRendu3d::new(ctx.format_sortie());
        config.profondeur = false;
        config.additif = true;
        config.liaisons = vec![TypeLiaison::Uniforme, TypeLiaison::Stockage { lecture_seule: true }];
        let pipeline_rendu = ctx.pipeline_3d("texture.particules.rendu", &config, || format!("{COMMUN}{RENDU}"))?;
        ctx.dessiner_3d(
            &pipeline_rendu,
            &Cible3d { couleur: &sortie.vue, profondeur: None, fond: [0.0, 0.0, 0.0, 0.0] },
            &[Liaison::Uniforme(bytemuck::bytes_of(&rendu)), Liaison::Stockage(tampon)],
            &Dessin { sommets: &[], indices: None, nb_sommets: 6, nb_instances: nombre },
        );
        Ok(Resultat::Image)
    }
}

operateur!("texture.particules", Particules);

#[cfg(test)]
mod tests {
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn scene(g: &mut History, couleur: [f32; 4]) -> (NodeId, NodeId) {
        let src = ajouter(g, "texture.couleur");
        param(g, src, "couleur", ParamValue::Couleur(couleur));
        let part = ajouter(g, "texture.particules");
        lier_emission(g, src, part);
        param(g, part, "nombre", ParamValue::Int(5000));
        param(g, part, "taux", ParamValue::Float(2_000_000.0));
        param(g, part, "vie", ParamValue::Float(10.0));
        param(g, part, "vie_alea", ParamValue::Float(0.0));
        param(g, part, "fondu_entree", ParamValue::Float(0.0));
        param(g, part, "fondu_sortie", ParamValue::Float(0.0));
        param(g, part, "taille_debut", ParamValue::Float(4.0));
        param(g, part, "taille_fin", ParamValue::Float(4.0));
        param(g, part, "intensite", ParamValue::Float(1.0));
        (src, part)
    }

    fn lier_emission(g: &mut History, src: NodeId, part: NodeId) {
        lier(g, src, part, "emission");
    }

    fn lumineux(e: &mut crate::Engine, n: NodeId) -> usize {
        e.read_rgba8(n).unwrap().pixels().filter(|p| p.0[0] > 8 || p.0[1] > 8 || p.0[2] > 8).count()
    }

    #[test]
    fn emission_depuis_une_texture_noire_n_emet_rien() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let (_, part) = scene(&mut g, [0.0, 0.0, 0.0, 1.0]);
        for i in 0..5 {
            e.evaluate(g.graph(), i as f32 / 60.0, &[part]).unwrap();
        }
        assert_eq!(e.erreur(part), None);
        assert_eq!(lumineux(&mut e, part), 0);
    }

    #[test]
    fn emission_depuis_une_texture_blanche_remplit() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let (_, part) = scene(&mut g, [1.0, 1.0, 1.0, 1.0]);
        for i in 0..5 {
            e.evaluate(g.graph(), i as f32 / 60.0, &[part]).unwrap();
        }
        assert_eq!(e.erreur(part), None);
        let total = e.taille(part).map_or(0, |(l, h)| (l * h) as usize);
        let n = lumineux(&mut e, part);
        assert!(n * 2 > total, "{n} pixels allumés sur {total}");
    }

    #[test]
    fn l_etat_persiste_d_une_image_a_l_autre() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let (src, part) = scene(&mut g, [1.0, 1.0, 1.0, 1.0]);
        for i in 0..5 {
            e.evaluate(g.graph(), i as f32 / 60.0, &[part]).unwrap();
        }
        let avant = lumineux(&mut e, part);
        assert!(avant > 0);
        // La source devient noire : plus aucune naissance, les particules vivantes restent.
        param(&mut g, src, "couleur", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0]));
        for i in 5..8 {
            e.evaluate(g.graph(), i as f32 / 60.0, &[part]).unwrap();
        }
        let apres = lumineux(&mut e, part);
        assert!(apres * 2 > avant, "avant {avant}, après {apres}");
    }

    #[test]
    fn l_explosion_emet_une_rafale() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let (_, part) = scene(&mut g, [1.0, 1.0, 1.0, 1.0]);
        param(&mut g, part, "taux", ParamValue::Float(0.0));
        param(&mut g, part, "explosion_nombre", ParamValue::Int(5000));
        e.evaluate(g.graph(), 0.0, &[part]).unwrap();
        e.evaluate(g.graph(), 1.0 / 60.0, &[part]).unwrap();
        assert_eq!(lumineux(&mut e, part), 0);
        param(&mut g, part, "explosion", ParamValue::Float(1.0));
        e.evaluate(g.graph(), 2.0 / 60.0, &[part]).unwrap();
        e.evaluate(g.graph(), 3.0 / 60.0, &[part]).unwrap();
        assert!(lumineux(&mut e, part) > 100);
    }

    /// Mesure : 1 million de particules en 1080p. Lancer à la main :
    /// `cargo test -p projekt-engine --release mesure_un_million -- --ignored --nocapture`.
    #[test]
    #[ignore = "mesure de performance, à lancer à la main"]
    fn mesure_un_million_de_particules_en_1080p() {
        let Some(mut e) = moteur() else { return };
        let mut g = History::new(Graph::new());
        let (src, part) = scene(&mut g, [1.0, 1.0, 1.0, 1.0]);
        for n in [src, part] {
            param(&mut g, n, "tex_resolution", ParamValue::Int(2));
            param(&mut g, n, "tex_largeur", ParamValue::Int(1920));
            param(&mut g, n, "tex_hauteur", ParamValue::Int(1080));
        }
        param(&mut g, part, "nombre", ParamValue::Int(1_000_000));
        param(&mut g, part, "taux", ParamValue::Float(300_000.0));
        param(&mut g, part, "vie", ParamValue::Float(4.0));
        param(&mut g, part, "rendu", ParamValue::Int(1));
        param(&mut g, part, "taille_debut", ParamValue::Float(3.0));
        param(&mut g, part, "taille_fin", ParamValue::Float(3.0));
        // Chauffe : on remplit le tampon (4 s de vie, 300 000 par seconde).
        for i in 0..300 {
            e.evaluate(g.graph(), i as f32 / 60.0, &[part]).unwrap();
        }
        let _ = e.read_rgba8(part).unwrap();
        let images = 120;
        let debut = std::time::Instant::now();
        for i in 0..images {
            e.evaluate(g.graph(), (300 + i) as f32 / 60.0, &[part]).unwrap();
        }
        let _ = e.read_rgba8(part).unwrap(); // attend la fin du GPU
        let ms = debut.elapsed().as_secs_f64() * 1000.0 / images as f64;
        println!("PERF particules : 1 000 000 particules, 1920x1080, {ms:.2} ms par image ({:.0} images/s)", 1000.0 / ms);
        assert_eq!(e.erreur(part), None);
    }
}
