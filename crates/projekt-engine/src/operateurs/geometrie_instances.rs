//! `geometrie.instances` : copie la géométrie d'entrée sur une grille, un cercle, une sphère,
//! des positions aléatoires ou des orbites. Le maillage reste partagé : seules les matrices et
//! les couleurs des instances sont calculées (et déposées dans un tampon d'instances GPU).
//!
//! Les copies se composent avec les instances de l'entrée (une copie de chaque instance
//! d'entrée à chaque emplacement), ce qui permet d'empiler des Instances.
//!
//! Orbites : la copie `i` tourne à `rayon + i * pas_rayon` autour de Y, à une vitesse
//! `vitesse * (rayon_i / rayon)^(-loi_vitesse)` (1,5 : troisième loi de Képler, les orbites
//! lointaines sont plus lentes), d'une phase de départ et d'une inclinaison propres, tirées
//! de la graine. En mouvement « Pendule », la copie oscille d'`amplitude` degrés autour de la
//! verticale, au bout d'un fil de longueur `rayon_i`, dans un plan tourné d'un angle au hasard
//! (jusqu'à `inclinaison`) autour de Y. Le nœud dépend alors du temps.

use std::f32::consts::TAU;
use std::rc::Rc;

use super::geometrie_commun::{NoeudGeometrie, Producteur};
use crate::geometrie::{Geometrie, INSTANCES_MAX, Instance, echelle, rotation_x, rotation_y, translation};
use crate::rendu3d::{Mat4, multiplier};
use crate::{Contexte, Params, operateur};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Disposition {
    Grille,
    Cercle,
    Sphere,
    Aleatoire,
    Orbites,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Reglages {
    pub disposition: Disposition,
    pub nombre: u32,
    pub grille: [u32; 3],
    pub espacement: f32,
    pub rayon: f32,
    pub graine: u32,
    pub echelle: f32,
    pub variation_echelle: f32,
    pub vers_le_centre: bool,
    pub couleur: [f32; 4],
    pub couleur_fin: [f32; 4],
    pub pendule: bool,
    pub pas_rayon: f32,
    pub vitesse: f32,
    pub loi_vitesse: f32,
    pub inclinaison: f32,
    pub amplitude: f32,
}

impl Reglages {
    fn depuis(p: &Params<'_>) -> Self {
        let n = |id: &str| p.entier(id).max(1) as u32;
        Self {
            disposition: match p.entier("disposition") {
                1 => Disposition::Cercle,
                2 => Disposition::Sphere,
                3 => Disposition::Aleatoire,
                4 => Disposition::Orbites,
                _ => Disposition::Grille,
            },
            nombre: n("nombre"),
            grille: [n("grille_x"), n("grille_y"), n("grille_z")],
            espacement: p.float("espacement"),
            rayon: p.float("rayon"),
            graine: p.entier("graine").max(0) as u32,
            echelle: p.float("echelle"),
            variation_echelle: p.float("variation_echelle"),
            vers_le_centre: p.booleen("orientation"),
            couleur: p.couleur("couleur"),
            couleur_fin: p.couleur("couleur_fin"),
            pendule: p.entier("mouvement") == 1,
            pas_rayon: p.float("pas_rayon"),
            vitesse: p.float("vitesse"),
            loi_vitesse: p.float("loi_vitesse"),
            inclinaison: p.float("inclinaison"),
            amplitude: p.float("amplitude"),
        }
    }

    /// Nombre d'emplacements produits.
    pub fn total(&self) -> usize {
        match self.disposition {
            Disposition::Grille => self.grille.iter().map(|&g| g as usize).product(),
            _ => self.nombre as usize,
        }
    }
}

/// Nombre pseudo-aléatoire dans [0, 1) pour (graine, copie, usage) : même suite à chaque calcul.
fn hasard(graine: u32, i: u32, k: u32) -> f32 {
    let mut h = graine.wrapping_mul(0x9e37_79b9) ^ i.wrapping_mul(0x85eb_ca6b) ^ k.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Rotation qui tourne +Z vers le centre (l'origine) depuis `p` (lacet puis tangage).
fn vers_le_centre(p: [f32; 3]) -> Mat4 {
    let long = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
    if long < 1e-9 {
        return crate::rendu3d::identite();
    }
    let d = [-p[0] / long, -p[1] / long, -p[2] / long];
    let lacet = d[0].atan2(d[2]).to_degrees();
    let tangage = -d[1].clamp(-1.0, 1.0).asin().to_degrees();
    multiplier(&rotation_y(lacet), &rotation_x(tangage))
}

/// Les emplacements demandés, à l'instant `temps` (secondes ; ne compte que pour les orbites).
pub(crate) fn emplacements(r: &Reglages, temps: f32) -> Vec<Instance> {
    let total = r.total().min(INSTANCES_MAX);
    let mut sortie = Vec::with_capacity(total);
    let n = total as f32;
    for i in 0..total as u32 {
        let t = if total > 1 { i as f32 / (n - 1.0) } else { 0.0 };
        let position: [f32; 3] = match r.disposition {
            Disposition::Grille => {
                let [nx, ny, nz] = r.grille;
                let (ix, iy, iz) = (i % nx, (i / nx) % ny, i / (nx * ny));
                let centre = |k: u32, n: u32| (k as f32 - (n as f32 - 1.0) / 2.0) * r.espacement;
                [centre(ix, nx), centre(iy, ny), centre(iz, nz)]
            }
            Disposition::Cercle => {
                let a = TAU * i as f32 / n;
                [r.rayon * a.cos(), 0.0, r.rayon * a.sin()]
            }
            Disposition::Sphere => {
                // Spirale de Fibonacci : points régulièrement répartis sur la sphère.
                let y = 1.0 - 2.0 * (i as f32 + 0.5) / n;
                let anneau = (1.0 - y * y).max(0.0).sqrt();
                let a = i as f32 * 2.399_963_1;
                [r.rayon * anneau * a.cos(), r.rayon * y, r.rayon * anneau * a.sin()]
            }
            Disposition::Aleatoire => {
                std::array::from_fn(|k| (hasard(r.graine, i, k as u32) * 2.0 - 1.0) * r.rayon)
            }
            Disposition::Orbites => {
                let rayon = r.rayon + r.pas_rayon * i as f32;
                let rapport = (rayon / r.rayon.max(1e-3)).max(1e-3);
                let vitesse = r.vitesse * rapport.powf(-r.loi_vitesse);
                let phase = hasard(r.graine, i, 0) * TAU;
                let angle = phase + (vitesse * temps).to_radians();
                let incl = hasard(r.graine, i, 1) * r.inclinaison;
                if r.pendule {
                    let theta = r.amplitude.to_radians() * angle.sin();
                    let local = [rayon * theta.sin(), -rayon * theta.cos(), 0.0];
                    let plan = rotation_y(incl);
                    crate::geometrie::transformer_point(&plan, local)
                } else {
                    let plan = multiplier(&rotation_y(hasard(r.graine, i, 2) * 360.0), &rotation_x(incl));
                    crate::geometrie::transformer_point(&plan, [rayon * angle.cos(), 0.0, rayon * angle.sin()])
                }
            }
        };
        let base = if r.vers_le_centre { vers_le_centre(position) } else { crate::rendu3d::identite() };
        let e = (r.echelle * (1.0 + r.variation_echelle * (hasard(r.graine, i, 3) * 2.0 - 1.0))).max(0.0);
        let matrice = multiplier(&translation(position), &multiplier(&base, &echelle([e, e, e])));
        let couleur = std::array::from_fn(|k| r.couleur[k] + (r.couleur_fin[k] - r.couleur[k]) * t);
        sortie.push(Instance { matrice, couleur });
    }
    sortie
}

#[derive(Default)]
struct Instances;

impl Producteur for Instances {
    const ENTREES: &'static [&'static str] = &["entree"];

    fn produire(&mut self, ctx: &Contexte<'_>) -> Result<Geometrie, String> {
        let entree = ctx.geometrie("entree").ok_or("l'entrée n'a pas de géométrie")?;
        let r = Reglages::depuis(&ctx.params);
        if r.total().saturating_mul(entree.instances.len()) > INSTANCES_MAX {
            return Err(format!("trop d'instances ({} copies, maximum {INSTANCES_MAX})", r.total() * entree.instances.len()));
        }
        let mut instances = Vec::with_capacity(r.total() * entree.instances.len());
        for nouvelle in emplacements(&r, ctx.temps) {
            for ancienne in &entree.instances {
                instances.push(Instance {
                    matrice: multiplier(&nouvelle.matrice, &ancienne.matrice),
                    couleur: std::array::from_fn(|k| nouvelle.couleur[k] * ancienne.couleur[k]),
                });
            }
        }
        Ok(Geometrie::avec_instances(Rc::clone(&entree.maillage), instances).heritant_de(&entree))
    }

    /// Les orbites avancent avec le temps ; les autres dispositions sont fixes.
    fn cle(&self, ctx: &Contexte<'_>) -> u64 {
        if ctx.params.entier("disposition") == 4 { u64::from(ctx.temps.to_bits()) } else { 0 }
    }
}

operateur!("geometrie.instances", NoeudGeometrie<Instances>);

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::geometrie_commun::tests::*;
    use crate::geometrie::transformer_point;
    use crate::tests::*;
    use projekt_graph::ParamValue;
    use std::rc::Rc;

    fn reglages(disposition: Disposition) -> Reglages {
        Reglages {
            disposition,
            nombre: 12,
            grille: [4, 1, 4],
            espacement: 2.0,
            rayon: 3.0,
            graine: 7,
            echelle: 1.0,
            variation_echelle: 0.0,
            vers_le_centre: false,
            couleur: [1.0; 4],
            couleur_fin: [1.0; 4],
            pendule: false,
            pas_rayon: 1.0,
            vitesse: 30.0,
            loi_vitesse: 1.5,
            inclinaison: 0.0,
            amplitude: 45.0,
        }
    }

    fn position(i: &Instance) -> [f32; 3] {
        transformer_point(&i.matrice, [0.0; 3])
    }

    fn norme(p: [f32; 3]) -> f32 {
        (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt()
    }

    #[test]
    fn la_grille_est_centree_et_a_le_bon_nombre_de_copies() {
        let v = emplacements(&reglages(Disposition::Grille), 0.0);
        assert_eq!(v.len(), 16);
        let somme = v.iter().fold([0.0; 3], |s, i| {
            let p = position(i);
            [s[0] + p[0], s[1] + p[1], s[2] + p[2]]
        });
        assert!(norme(somme) < 1e-4, "grille centrée sur l'origine : {somme:?}");
        assert!((position(&v[1])[0] - position(&v[0])[0] - 2.0).abs() < 1e-5);
    }

    #[test]
    fn cercle_et_sphere_respectent_le_rayon() {
        for d in [Disposition::Cercle, Disposition::Sphere] {
            let v = emplacements(&reglages(d), 0.0);
            assert_eq!(v.len(), 12);
            assert!(v.iter().all(|i| (norme(position(i)) - 3.0).abs() < 1e-4), "{d:?}");
        }
        // Le cercle reste dans le plan XZ.
        assert!(emplacements(&reglages(Disposition::Cercle), 0.0).iter().all(|i| position(i)[1] == 0.0));
    }

    #[test]
    fn l_aleatoire_est_borne_et_reproductible() {
        let r = reglages(Disposition::Aleatoire);
        let (a, b) = (emplacements(&r, 0.0), emplacements(&r, 5.0));
        assert_eq!(a, b, "même graine, même résultat, quel que soit le temps");
        assert!(a.iter().all(|i| position(i).iter().all(|c| c.abs() <= 3.0)));
        let autre = emplacements(&Reglages { graine: 8, ..r }, 0.0);
        assert_ne!(a, autre);
    }

    #[test]
    fn les_orbites_ont_un_rayon_par_copie_et_tournent_avec_le_temps() {
        let r = reglages(Disposition::Orbites);
        let (t0, t1) = (emplacements(&r, 0.0), emplacements(&r, 2.0));
        for (i, (a, b)) in t0.iter().zip(&t1).enumerate() {
            let attendu = 3.0 + i as f32;
            assert!((norme(position(a)) - attendu).abs() < 1e-4);
            assert!((norme(position(b)) - attendu).abs() < 1e-4);
            assert_ne!(position(a), position(b), "la copie {i} doit avoir bougé");
        }
        // Plus loin, plus lent (Képler) : la copie 0 avance plus vite que la dernière.
        let angle = |a: [f32; 3], b: [f32; 3]| (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) / (norme(a) * norme(b));
        let (p0, q0) = (position(&t0[0]), position(&t1[0]));
        let (p11, q11) = (position(&t0[11]), position(&t1[11]));
        assert!(angle(p0, q0) < angle(p11, q11));
    }

    #[test]
    fn l_inclinaison_sort_les_orbites_du_plan() {
        let r = Reglages { inclinaison: 60.0, ..reglages(Disposition::Orbites) };
        let v = emplacements(&r, 1.0);
        assert!(v.iter().any(|i| position(i)[1].abs() > 0.1));
        assert!(v.iter().all(|i| (norme(position(i)) - 3.0).abs() < 12.0));
    }

    #[test]
    fn le_pendule_oscille_sous_son_pivot_a_longueur_constante() {
        let r = Reglages { pendule: true, pas_rayon: 0.0, ..reglages(Disposition::Orbites) };
        for t in [0.0, 1.0, 2.5] {
            for i in emplacements(&r, t) {
                let p = position(&i);
                assert!((norme(p) - 3.0).abs() < 1e-4);
                assert!(p[1] < 0.0, "le pendule reste sous son pivot : {p:?}");
            }
        }
    }

    #[test]
    fn la_couleur_va_de_la_premiere_a_la_derniere_copie() {
        let r = Reglages { couleur: [1.0, 0.0, 0.0, 1.0], couleur_fin: [0.0, 0.0, 1.0, 1.0], ..reglages(Disposition::Cercle) };
        let v = emplacements(&r, 0.0);
        assert_eq!(v[0].couleur, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(v[11].couleur, [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn tourner_vers_le_centre_oriente_z_vers_l_origine() {
        let r = Reglages { vers_le_centre: true, ..reglages(Disposition::Sphere) };
        for i in emplacements(&r, 0.0) {
            let p = position(&i);
            // L'image du vecteur +Z (direction, sans translation) pointe vers le centre.
            let z = [i.matrice[2][0], i.matrice[2][1], i.matrice[2][2]];
            let cos = -(z[0] * p[0] + z[1] * p[1] + z[2] * p[2]) / (norme(z) * norme(p));
            assert!(cos > 0.999, "cos = {cos}");
        }
    }

    #[test]
    fn le_noeud_copie_la_geometrie_et_compose_avec_les_instances_d_entree() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let sphere = ajouter(&mut g, "geometrie.sphere");
        let a = ajouter(&mut g, "geometrie.instances");
        lier(&mut g, sphere, a, "entree");
        param(&mut g, a, "grille_x", ParamValue::Int(3));
        param(&mut g, a, "grille_z", ParamValue::Int(2));
        let b = ajouter(&mut g, "geometrie.instances");
        lier(&mut g, a, b, "entree");
        param(&mut g, b, "disposition", ParamValue::Int(1));
        param(&mut g, b, "nombre", ParamValue::Int(5));
        e.evaluate(g.graph(), 0.0, &[b]).unwrap();
        assert_eq!(e.erreur(a), None);
        assert_eq!(e.erreur(b), None);
        let (ga, gb, gs) = (e.geometrie(a).unwrap(), e.geometrie(b).unwrap(), e.geometrie(sphere).unwrap());
        assert_eq!(ga.nb_instances(), 6);
        assert_eq!(gb.nb_instances(), 30);
        assert!(Rc::ptr_eq(&gs.maillage, &gb.maillage), "un seul maillage pour toutes les copies");
        assert!(apercu_dessine(&e, b));
    }

    #[test]
    fn un_nombre_d_instances_demesure_est_refuse() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let sphere = ajouter(&mut g, "geometrie.sphere");
        let a = ajouter(&mut g, "geometrie.instances");
        lier(&mut g, sphere, a, "entree");
        for p in ["grille_x", "grille_z"] {
            param(&mut g, a, p, ParamValue::Int(200));
        }
        param(&mut g, a, "grille_y", ParamValue::Int(200));
        e.evaluate(g.graph(), 0.0, &[a]).unwrap();
        assert!(e.erreur(a).is_some_and(|m| m.contains("trop d'instances")));
    }

    #[test]
    fn les_orbites_sont_recalculees_avec_le_temps_et_les_autres_non() {
        let Some(mut e) = moteur() else { return };
        let mut g = nouveau();
        let sphere = ajouter(&mut g, "geometrie.sphere");
        let a = ajouter(&mut g, "geometrie.instances");
        lier(&mut g, sphere, a, "entree");
        e.evaluate(g.graph(), 0.0, &[a]).unwrap();
        let avant = e.geometrie(a).unwrap().clone();
        e.evaluate(g.graph(), 1.0, &[a]).unwrap();
        assert!(Rc::ptr_eq(&avant, e.geometrie(a).unwrap()), "grille : géométrie en cache");
        param(&mut g, a, "disposition", ParamValue::Int(4));
        e.evaluate(g.graph(), 1.0, &[a]).unwrap();
        let t1 = e.geometrie(a).unwrap().clone();
        e.evaluate(g.graph(), 2.0, &[a]).unwrap();
        assert!(!Rc::ptr_eq(&t1, e.geometrie(a).unwrap()), "orbites : nouvelle géométrie à chaque instant");
        assert_ne!(t1.instances[1], e.geometrie(a).unwrap().instances[1]);
    }
}
