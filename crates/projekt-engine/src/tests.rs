use projekt_graph::{Command, Graph, History, NodeId, ParamValue};

use crate::Engine;

// Aides partagées : les tests d'un opérateur, écrits dans son propre fichier de
// `src/operateurs/`, les importent par `use crate::tests::*;`.

/// Moteur headless. Sans adaptateur GPU, le test échoue, sauf si `PROJEKT_SANS_GPU=1`
/// (machine sans GPU) : le test est alors sauté explicitement (`None`).
pub(crate) fn moteur() -> Option<Engine> {
    match Engine::new_headless() {
        Ok(mut e) => {
            e.set_resolution(64, 36);
            Some(e)
        }
        Err(err) if std::env::var("PROJEKT_SANS_GPU").is_ok_and(|v| v == "1") => {
            eprintln!("test sauté (PROJEKT_SANS_GPU=1) : {err}");
            None
        }
        Err(err) => panic!("aucun adaptateur GPU ({err}) ; définir PROJEKT_SANS_GPU=1 pour sauter ces tests"),
    }
}

pub(crate) fn ajouter(g: &mut History, kind: &str) -> NodeId {
    g.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], nom: None }).unwrap().created.unwrap()
}

pub(crate) fn param(g: &mut History, node: NodeId, p: &str, v: ParamValue) {
    g.apply(Command::SetParam { node, param: p.into(), value: v }).unwrap();
}

pub(crate) fn lier(g: &mut History, de: NodeId, vers: NodeId, port: &str) {
    g.apply(Command::Connect { from: (de, "sortie".into()), to: (vers, port.into()) }).unwrap();
}

pub(crate) fn supprimer_lien(g: &mut History, de: NodeId, vers: NodeId, port: &str) {
    g.apply(Command::Disconnect { from: (de, "sortie".into()), to: (vers, port.into()) }).unwrap();
}

pub(crate) fn proche(a: u8, b: u8) -> bool {
    a.abs_diff(b) <= 1
}

#[test]
fn couleur_constante_au_pixel_pres() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let c = ajouter(&mut g, "texture.couleur");
    param(&mut g, c, "couleur", ParamValue::Couleur([1.0, 0.0, 0.2, 1.0]));
    e.evaluate(g.graph(), 0.0, &[c]).unwrap();
    let img = e.read_rgba8(c).unwrap();
    assert_eq!(img.dimensions(), (64, 36));
    for p in img.pixels() {
        assert_eq!(p.0, [255, 0, 51, 255]);
    }
}

#[test]
fn bruit_varie_dans_l_image() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let n = ajouter(&mut g, "texture.bruit");
    e.evaluate(g.graph(), 0.0, &[n]).unwrap();
    let img = e.read_rgba8(n).unwrap();
    let premier = img.get_pixel(0, 0).0[0];
    assert!(img.pixels().any(|p| p.0[0].abs_diff(premier) > 8), "bruit uniforme");
    assert!(img.pixels().all(|p| p.0[3] == 255 && p.0[0] == p.0[1]));
}

#[test]
fn shader_valide() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let s = ajouter(&mut g, "texture.shader");
    param(
        &mut g,
        s,
        "code",
        ParamValue::Texte("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(p1, 0.0, 1.0, 1.0); }".into()),
    );
    param(&mut g, s, "p1", ParamValue::Float(1.0));
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert!(e.erreur(s).is_none());
    let img = e.read_rgba8(s).unwrap();
    assert_eq!(img.get_pixel(3, 3).0, [255, 0, 255, 255]);
}

#[test]
fn shader_invalide_garde_la_derniere_image_valide() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let s = ajouter(&mut g, "texture.shader");
    param(
        &mut g,
        s,
        "code",
        ParamValue::Texte("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(0.0, 1.0, 0.0, 1.0); }".into()),
    );
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(1, 1).0, [0, 255, 0, 255]);

    // Code cassé sur la deuxième ligne.
    param(
        &mut g,
        s,
        "code",
        ParamValue::Texte("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {\n    return vec4<f32>(inconnue, 1.0);\n}".into()),
    );
    e.evaluate(g.graph(), 0.1, &[s]).expect("le rendu ne s'arrête pas");
    let msg = e.erreur(s).expect("erreur rapportée sur le nœud").to_string();
    eprintln!("message : {msg}");
    assert!(msg.contains("inconnue"), "{msg}");
    assert!(msg.contains("wgsl:2:"), "ligne 2 attendue : {msg}");
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(1, 1).0, [0, 255, 0, 255]);

    // Correction : l'erreur disparaît et l'image change.
    param(
        &mut g,
        s,
        "code",
        ParamValue::Texte("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(0.0, 0.0, 1.0, 1.0); }".into()),
    );
    e.evaluate(g.graph(), 0.2, &[s]).unwrap();
    assert!(e.erreur(s).is_none());
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(1, 1).0, [0, 0, 255, 255]);
}

#[test]
fn nœud_inchange_non_recalcule_et_textures_reutilisees() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let c = ajouter(&mut g, "texture.couleur");
    let n = ajouter(&mut g, "texture.bruit");
    param(&mut g, n, "vitesse", ParamValue::Float(1.0));
    let m = ajouter(&mut g, "texture.mix");
    lier(&mut g, c, m, "a");
    lier(&mut g, n, m, "b");
    let r1 = e.evaluate(g.graph(), 0.0, &[m]).unwrap();
    assert_eq!(r1.recalcules.len(), 3);
    // Le temps change : seul le bruit (temporel) et son dépendant sont recalculés.
    let r2 = e.evaluate(g.graph(), 1.0, &[m]).unwrap();
    assert_eq!(r2.reutilises, vec![c]);
    assert_eq!(r2.recalcules, vec![n, m]);
    assert!(e.temps_calcul(n).is_some());
    // Rien ne change : tout est réutilisé.
    let r3 = e.evaluate(g.graph(), 1.0, &[m]).unwrap();
    assert!(r3.recalcules.is_empty());
    // Modification de la couleur : elle et le mélange.
    param(&mut g, c, "couleur", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0]));
    let r4 = e.evaluate(g.graph(), 1.0, &[m]).unwrap();
    assert_eq!(r4.recalcules, vec![c, m]);
    // Pas d'allocation supplémentaire, et recyclage d'un nœud supprimé.
    assert_eq!(e.textures_creees(), 3);
    g.apply(Command::RemoveNode { node: m }).unwrap();
    e.evaluate(g.graph(), 1.0, &[c]).unwrap();
    assert_eq!(e.textures_libres(), 1);
    let c2 = ajouter(&mut g, "texture.couleur");
    e.evaluate(g.graph(), 1.0, &[c2]).unwrap();
    assert_eq!(e.textures_creees(), 3);
}

#[test]
fn dt_propre_a_chaque_noeud_temporel() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    // `a` est évalué à chaque image (sortie), `b` une image sur deux (aperçu animé).
    let a = ajouter(&mut g, "texture.bruit");
    let b = ajouter(&mut g, "texture.bruit");
    param(&mut g, a, "vitesse", ParamValue::Float(1.0));
    param(&mut g, b, "vitesse", ParamValue::Float(1.0));
    let image = 1.0 / 60.0;
    for i in 0..=6 {
        let t = i as f32 * image;
        e.evaluate(g.graph(), t, &[a]).unwrap();
        if i % 2 == 0 {
            e.evaluate(g.graph(), t, &[b]).unwrap();
        }
        if i > 0 {
            assert!((e.dt(a).unwrap() - image).abs() < 1e-5, "dt de a : {:?}", e.dt(a));
        }
        if i > 0 && i % 2 == 0 {
            assert!((e.dt(b).unwrap() - 2.0 * image).abs() < 1e-5, "dt de b : {:?}", e.dt(b));
        }
    }
    // Premier calcul : pas de temps nul.
    let c = ajouter(&mut g, "texture.bruit");
    param(&mut g, c, "vitesse", ParamValue::Float(1.0));
    e.evaluate(g.graph(), 1.0, &[c]).unwrap();
    assert_eq!(e.dt(c), Some(0.0));
}

#[test]
fn image_entierement_reutilisee_sans_soumission() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let c = ajouter(&mut g, "texture.couleur");
    e.evaluate(g.graph(), 0.0, &[c]).unwrap();
    // Rien à recalculer : l'évaluation ne fait rien et le résultat reste lisible.
    let r = e.evaluate(g.graph(), 0.0, &[c]).unwrap();
    assert!(r.recalcules.is_empty());
    assert_eq!(e.read_rgba8(c).unwrap().dimensions(), (64, 36));
}

#[test]
fn lfo_evalue() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let l = ajouter(&mut g, "valeur.lfo");
    e.evaluate(g.graph(), 0.25, &[l]).unwrap();
    assert!((e.valeur(l).unwrap() - 1.0).abs() < 1e-5);
}

#[test]
fn entree_obligatoire_non_reliee_signalee_a_l_evaluation() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let a = ajouter(&mut g, "texture.couleur");
    param(&mut g, a, "couleur", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
    let m = ajouter(&mut g, "texture.mix");
    let s = ajouter(&mut g, "sortie.ecran");
    // L'édition accepte le graphe incomplet ; l'évaluation signale l'erreur sur les nœuds.
    e.evaluate(g.graph(), 0.0, &[m, s]).unwrap();
    assert_eq!(e.erreur(m), Some("entrées non reliées : a, b"));
    assert_eq!(e.erreur(s), Some("entrée non reliée : entree"));
    assert!(e.texture(s).is_none());
    lier(&mut g, a, m, "a");
    e.evaluate(g.graph(), 0.0, &[m]).unwrap();
    assert_eq!(e.erreur(m), Some("entrée non reliée : b"));
    lier(&mut g, a, m, "b");
    lier(&mut g, m, s, "entree");
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert!(e.erreur(m).is_none());
    assert!(e.erreur(s).is_none());
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(0, 0).0, [255, 0, 0, 255]);
    // Lien débranché : erreur signalée, mais la sortie garde sa dernière source (pas de noir).
    supprimer_lien(&mut g, m, s, "entree");
    e.evaluate(g.graph(), 0.1, &[s]).unwrap();
    assert_eq!(e.erreur(s), Some("entrée non reliée : entree"));
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(0, 0).0, [255, 0, 0, 255]);
    // Le shader a des entrées optionnelles : pas d'erreur sans lien.
    let sh = ajouter(&mut g, "texture.shader");
    e.evaluate(g.graph(), 0.0, &[sh]).unwrap();
    assert!(e.erreur(sh).is_none());
}

#[test]
fn chaque_noeud_du_registre_a_un_operateur_et_inversement() {
    use std::collections::BTreeSet;
    // Les nœuds structurels (composants et leurs ports) ne sont jamais évalués.
    let kinds: BTreeSet<&str> = projekt_graph::registry().list().filter(|k| !k.structurel).map(|k| k.id.as_str()).collect();
    let mut ops = BTreeSet::new();
    for f in crate::fabriques() {
        assert!(ops.insert(f.kind), "opérateur « {} » déclaré deux fois", f.kind);
    }
    let sans_operateur: Vec<_> = kinds.difference(&ops).collect();
    let sans_definition: Vec<_> = ops.difference(&kinds).collect();
    assert!(sans_operateur.is_empty(), "nœuds sans opérateur : {sans_operateur:?}");
    assert!(sans_definition.is_empty(), "opérateurs sans définition : {sans_definition:?}");
    for k in ["texture.couleur", "texture.bruit", "texture.shader", "texture.mix", "sortie.ecran", "valeur.lfo"] {
        assert!(ops.contains(k), "{k}");
    }
}

pub(crate) fn entier(g: &mut History, node: NodeId, p: &str, v: i32) {
    param(g, node, p, ParamValue::Int(v));
}

#[test]
fn resolution_par_noeud_heritee_fixee_ou_projet() {
    use projekt_graph::resolution::*;
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let a = ajouter(&mut g, "texture.couleur");
    param(&mut g, a, "couleur", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
    let b = ajouter(&mut g, "texture.couleur");
    param(&mut g, b, "couleur", ParamValue::Couleur([0.0, 0.0, 1.0, 1.0]));
    let m = ajouter(&mut g, "texture.mix");
    let s = ajouter(&mut g, "sortie.ecran");
    lier(&mut g, a, m, "a");
    lier(&mut g, b, m, "b");
    lier(&mut g, m, s, "entree");
    // Par défaut : tout à la résolution du projet (imposée à 64x36 par le moteur de test).
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert_eq!(e.taille(m), Some((64, 36)));
    assert_eq!(e.format(m), Some(FormatTexture::Rgba16Float));
    // a fixée à 16x8 : le mélange hérite de sa première entrée, la sortie suit.
    entier(&mut g, a, PARAM_RESOLUTION, ModeResolution::Fixee as i32);
    entier(&mut g, a, PARAM_LARGEUR, 16);
    entier(&mut g, a, PARAM_HAUTEUR, 8);
    let r = e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert_eq!(r.recalcules, vec![a, m, s]);
    assert_eq!(e.taille(a), Some((16, 8)));
    assert_eq!(e.taille(b), Some((64, 36)));
    assert_eq!(e.taille(m), Some((16, 8)));
    let img = e.read_rgba8(s).unwrap();
    assert_eq!(img.dimensions(), (16, 8));
    let p = img.get_pixel(3, 3).0;
    assert!(proche(p[0], 128) && proche(p[2], 128), "{p:?}");
    // Le mélange en mode projet : résolution du projet, quelle que soit l'entrée.
    entier(&mut g, m, PARAM_RESOLUTION, ModeResolution::Projet as i32);
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert_eq!(e.taille(m), Some((64, 36)));
    // Résolution du projet portée par le graphe, dès que le moteur ne l'impose plus.
    e.resolution_du_graphe();
    g.apply(Command::SetResolution { resolution: [40, 20] }).unwrap();
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert_eq!(e.resolution(), (40, 20));
    assert_eq!(e.taille(m), Some((40, 20)));
    assert_eq!(e.taille(b), Some((40, 20)));
    assert_eq!(e.taille(a), Some((16, 8)));
}

#[test]
fn format_rgba8_et_pool_par_resolution_et_format() {
    use projekt_graph::resolution::*;
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let c = ajouter(&mut g, "texture.couleur");
    param(&mut g, c, "couleur", ParamValue::Couleur([1.0, 0.0, 0.2, 1.0]));
    entier(&mut g, c, PARAM_FORMAT, FormatTexture::Rgba8 as i32);
    let sh = ajouter(&mut g, "texture.shader");
    param(
        &mut g,
        sh,
        "code",
        ParamValue::Texte("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return echantillon(a, uv); }".into()),
    );
    lier(&mut g, c, sh, "a");
    entier(&mut g, sh, PARAM_FORMAT, FormatTexture::Rgba8 as i32);
    e.evaluate(g.graph(), 0.0, &[sh]).unwrap();
    assert!(e.erreur(sh).is_none(), "{:?}", e.erreur(sh));
    assert_eq!(e.format(c), Some(FormatTexture::Rgba8));
    assert_eq!(e.read_rgba8(c).unwrap().get_pixel(0, 0).0, [255, 0, 51, 255]);
    assert_eq!(e.read_rgba8(sh).unwrap().get_pixel(5, 5).0, [255, 0, 51, 255]);
    assert_eq!(e.textures_creees(), 2);
    // Retour au format flottant : nouvelle texture, l'ancienne (RGBA8) retourne au pool.
    entier(&mut g, sh, PARAM_FORMAT, FormatTexture::Rgba16Float as i32);
    e.evaluate(g.graph(), 0.0, &[sh]).unwrap();
    assert_eq!(e.format(sh), Some(FormatTexture::Rgba16Float));
    assert_eq!(e.read_rgba8(sh).unwrap().get_pixel(5, 5).0, [255, 0, 51, 255]);
    assert_eq!(e.textures_creees(), 3);
    assert_eq!(e.textures_libres(), 1);
    // Un nouveau nœud RGBA8 de même taille reprend la texture du pool.
    let c2 = ajouter(&mut g, "texture.couleur");
    entier(&mut g, c2, PARAM_FORMAT, FormatTexture::Rgba8 as i32);
    e.evaluate(g.graph(), 0.0, &[c2]).unwrap();
    assert_eq!(e.textures_creees(), 3);
    assert_eq!(e.textures_libres(), 0);
}

fn lier_canal(g: &mut History, node: NodeId, param: &str, source: NodeId, canal: &str, echelle: f32, decalage: f32) {
    let mut l = projekt_graph::Liaison::new(source, canal);
    l.echelle = echelle;
    l.decalage = decalage;
    g.apply(Command::BindParam { node, param: param.into(), liaison: l }).unwrap();
}

#[test]
fn bruit_dont_l_echelle_est_liee_a_un_lfo() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let lfo = ajouter(&mut g, "valeur.lfo");
    param(&mut g, lfo, "frequence", ParamValue::Float(1.0));
    let b = ajouter(&mut g, "texture.bruit");
    param(&mut g, b, "vitesse", ParamValue::Float(0.0));
    // Témoin : sans liaison, deux temps donnent la même image.
    e.evaluate(g.graph(), 0.1, &[b]).unwrap();
    let t1 = e.read_rgba8(b).unwrap();
    e.evaluate(g.graph(), 0.35, &[b]).unwrap();
    assert_eq!(t1, e.read_rgba8(b).unwrap());
    // Liée : echelle = 8 + 6 * lfo, donc l'image suit le temps.
    lier_canal(&mut g, b, "echelle", lfo, "valeur", 6.0, 8.0);
    e.evaluate(g.graph(), 0.1, &[b]).unwrap();
    let a = e.read_rgba8(b).unwrap();
    let v1 = e.valeur_liee(b, "echelle").cloned();
    e.evaluate(g.graph(), 0.35, &[b]).unwrap();
    let c = e.read_rgba8(b).unwrap();
    let v2 = e.valeur_liee(b, "echelle").cloned();
    assert_ne!(a, c);
    assert_ne!(v1, v2);
    assert!(e.avertissement(b).is_none());
    // Délier rend la valeur de base.
    g.apply(Command::UnbindParam { node: b, param: "echelle".into() }).unwrap();
    e.evaluate(g.graph(), 0.35, &[b]).unwrap();
    assert!(e.valeur_liee(b, "echelle").is_none());
    assert_eq!(e.read_rgba8(b).unwrap(), t1);
}

#[test]
fn canal_absent_valeur_de_base_et_avertissement() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let lfo = ajouter(&mut g, "valeur.lfo");
    let b = ajouter(&mut g, "texture.bruit");
    param(&mut g, b, "vitesse", ParamValue::Float(0.0));
    e.evaluate(g.graph(), 0.0, &[b]).unwrap();
    let base = e.read_rgba8(b).unwrap();
    lier_canal(&mut g, b, "echelle", lfo, "nexiste_pas", 6.0, 8.0);
    e.evaluate(g.graph(), 0.0, &[b]).unwrap();
    assert!(e.avertissement(b).is_some_and(|a| a.contains("nexiste_pas")));
    assert!(e.valeur_liee(b, "echelle").is_none());
    assert_eq!(e.read_rgba8(b).unwrap(), base);
}

/// Graphe de test : couleur -> flou -> rétroaction -> mix.a ; bruit -> mix.b ; mix -> sortie.
fn graphe_a_grouper() -> (History, [NodeId; 6]) {
    let mut g = History::new(Graph::new());
    let c = ajouter(&mut g, "texture.couleur");
    param(&mut g, c, "couleur", ParamValue::Couleur([0.9, 0.2, 0.1, 1.0]));
    let f = ajouter(&mut g, "texture.flou");
    let r = ajouter(&mut g, "texture.retroaction");
    let b = ajouter(&mut g, "texture.bruit");
    let m = ajouter(&mut g, "texture.mix");
    let s = ajouter(&mut g, "sortie.ecran");
    lier(&mut g, c, f, "entree");
    lier(&mut g, f, r, "entree");
    lier(&mut g, r, m, "a");
    lier(&mut g, b, m, "b");
    lier(&mut g, m, s, "entree");
    (g, [c, f, r, b, m, s])
}

#[test]
fn le_rendu_est_identique_avant_et_apres_groupement() {
    let Some(mut e) = moteur() else { return };
    let (mut g, [c, f, r, _, m, s]) = graphe_a_grouper();
    let rendre = |e: &mut Engine, g: &Graph| {
        for i in 0..3 {
            e.evaluate(g, i as f32 * 0.1, &[s]).unwrap();
        }
        e.read_rgba8(s).unwrap()
    };
    let avant = rendre(&mut e, g.graph());
    // Groupement du milieu, puis d'un composant imbriqué : même image, sans erreur.
    let comp = g.apply(Command::Group { nodes: vec![f, r, m], nom: None }).unwrap().created.unwrap();
    g.apply(Command::Group { nodes: vec![f], nom: Some("Sous".into()) }).unwrap();
    let mut e2 = moteur().unwrap();
    let apres = rendre(&mut e2, g.graph());
    assert_eq!(avant, apres);
    for n in [c, f, r, m, s] {
        assert!(e2.erreur(n).is_none(), "{n:?} : {:?}", e2.erreur(n));
    }
    // Le même moteur, réévalué après groupement : rien n'est recalculé (caches par nœud gardés).
    let rapport = e.evaluate(g.graph(), 0.2, &[s]).unwrap();
    assert!(!rapport.recalcules.contains(&f) && !rapport.recalcules.contains(&m), "{rapport:?}");
    assert_eq!(e.read_rgba8(s).unwrap(), avant);
    // Le composant lui-même n'est jamais évalué.
    assert!(!rapport.recalcules.contains(&comp) && !rapport.reutilises.contains(&comp));
}

#[test]
fn deux_instances_d_un_composant_ont_chacune_leur_etat() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let c1 = ajouter(&mut g, "texture.couleur");
    param(&mut g, c1, "couleur", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
    let c2 = ajouter(&mut g, "texture.couleur");
    param(&mut g, c2, "couleur", ParamValue::Couleur([0.0, 0.0, 1.0, 1.0]));
    let r = ajouter(&mut g, "texture.retroaction");
    lier(&mut g, c1, r, "entree");
    let comp = g.apply(Command::Group { nodes: vec![r], nom: None }).unwrap().created.unwrap();
    // Seconde instance, importée depuis le fichier du composant et reliée à l'autre couleur.
    let fichier = g.graph().exporter_composant(comp).unwrap();
    let (cmd, copie) = fichier.commande_importer(g.graph(), [0.0, 300.0], None).unwrap();
    g.apply(cmd).unwrap();
    let entree = g.graph().entrees_de(copie)[0].nom.clone();
    g.apply(Command::Connect { from: (c2, "sortie".into()), to: (copie, entree) }).unwrap();
    let r2 = g.graph().enfants(Some(copie)).find(|n| n.kind == "texture.retroaction").unwrap().id;
    for i in 0..3 {
        e.evaluate(g.graph(), i as f32, &[r, r2]).unwrap();
    }
    assert_eq!(e.read_rgba8(r).unwrap().get_pixel(0, 0).0, [255, 0, 0, 255]);
    assert_eq!(e.read_rgba8(r2).unwrap().get_pixel(0, 0).0, [0, 0, 255, 255]);
}

/// Exemple `pendules-ableton.projekt` : la position du transport Ableton fait bouger les
/// pendules (à 0 ils sont alignés, image presque noire), et une note du slot 1 produit un flash.
#[test]
fn pendules_ableton_suivent_la_position_et_flashent() {
    use std::time::{Duration, Instant};
    let Some(mut e) = moteur() else { return };
    let g = Graph::from_json(include_str!("../../../examples/v3/pendules-ableton.projekt")).unwrap();
    let sortie = g.nodes().find(|n| n.kind == "sortie.ecran").unwrap().id;
    let t0 = Instant::now();
    // Image après 30 images évaluées, transport arrêté à `beats` plus les `messages` reçus.
    let rendre = |e: &mut crate::Engine, beats: f32, messages: &[(Duration, projekt_link_core::osc::Incoming)]| {
        let mut recus = vec![(Duration::ZERO, msg_transport(false, 120.0, beats, 4, 4))];
        recus.extend_from_slice(messages);
        e.set_ableton(Some(ableton_simule(t0, &recus, Duration::ZERO)));
        for k in (0..30).rev() {
            e.evaluate(&g, -(k as f32) / 30.0, &[sortie]).unwrap();
        }
        e.read_rgba8(sortie).unwrap()
    };
    let luminosite = |img: &image::RgbaImage| {
        let total: f64 = img.pixels().map(|p| p.0[..3].iter().map(|c| *c as f64).sum::<f64>()).sum();
        total / (3.0 * img.pixels().count() as f64)
    };

    let zero = rendre(&mut e, 0.0, &[]);
    let p100 = rendre(&mut e, 100.0, &[]);
    let p101 = rendre(&mut e, 101.0, &[]);
    assert!(luminosite(&zero) < 2.0, "à la position 0, image presque noire ({})", luminosite(&zero));
    assert!(luminosite(&p100) > 10.0, "à la position 100, image non noire ({})", luminosite(&p100));
    assert!(p100.pixels().zip(p101.pixels()).any(|(a, b)| a != b), "l'image ne change pas avec la position");

    // Une note du slot 1 (mode frappe) fait flasher la sortie.
    let frappe = rendre(&mut e, 100.0, &[(Duration::ZERO, msg_note(1, 60, 1.0))]);
    assert!(
        luminosite(&frappe) > luminosite(&p100) + 20.0,
        "la note ne fait pas flasher : {} contre {}",
        luminosite(&frappe),
        luminosite(&p100)
    );
}

/// Projet `soleil.projekt` : vidéo du Soleil (`media/soleil.mp4`), contours, relief 3D, particules,
/// datamosh, incrustation, réactif à l'audio et à Ableton.
const SOLEIL: &str = include_str!("../../../examples/v3/soleil.projekt");

/// Moyenne de luminance (0 à 255) de l'image, canaux RGB.
fn luminance_moyenne(img: &image::RgbaImage) -> f64 {
    let total: f64 = img.pixels().map(|p| p.0[..3].iter().map(|c| *c as f64).sum::<f64>()).sum();
    total / (3.0 * img.pixels().count() as f64)
}

/// Rendu du projet Soleil après 30 images évaluées, la dernière à t = 1 s (mode calé).
fn rendre_soleil(e: &mut crate::Engine, g: &Graph) -> image::RgbaImage {
    let sortie = g.nodes().find(|n| n.kind == "sortie.ecran").unwrap().id;
    for k in (0..30).rev() {
        e.evaluate(g, 1.0 - k as f32 / 30.0, &[sortie]).unwrap();
    }
    e.read_rgba8(sortie).unwrap()
}

/// Erreurs des nœuds du projet, hors `audio.analyse` (qui dépend du périphérique de la machine)
/// et hors les noms `tolerees`.
fn erreurs_soleil(e: &crate::Engine, g: &Graph, tolerees: &[&str]) -> Vec<String> {
    g.nodes()
        .filter(|n| n.kind != "audio.analyse" && !tolerees.contains(&n.nom.as_str()))
        .filter_map(|n| e.erreur(n.id).map(|m| format!("« {} » : {m}", n.nom)))
        .collect()
}

/// Dossier vide, propre au test, où ranger le média du projet.
fn dossier_soleil(nom: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("projekt-soleil-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `media/soleil.mp4` de remplacement, généré par ffmpeg : disque lumineux sur fond sombre et grain.
/// Renvoie `false` si ffmpeg est absent (le test est alors sauté).
#[cfg(feature = "video")]
fn soleil_genere(dossier: &std::path::Path, taille: &str, secondes: u32) -> bool {
    std::fs::create_dir_all(dossier.join("media")).unwrap();
    std::process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"])
        .arg(format!(
            "nullsrc=s={taille}:r=25,geq=lum='min(255,255*exp(-((X-W/2)*(X-W/2)+(Y-H/2)*(Y-H/2))/(2*(H/4)*(H/4)))+30*random(1))':cb=128:cr=170"
        ))
        .args(["-t", &secondes.to_string(), "-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(dossier.join("media").join("soleil.mp4"))
        .status()
        .is_ok_and(|s| s.success())
}

/// Sans `media/soleil.mp4`, seul le nœud vidéo signale l'erreur et le repli orangé (bruit
/// animé et carte de couleurs, sous la vidéo) donne une image non noire.
#[test]
fn soleil_sans_video_rend_le_repli() {
    let Some(mut e) = moteur() else { return };
    let dossier = dossier_soleil("sans-video");
    e.set_dossier_projet(Some(&dossier));
    let g = Graph::from_json(SOLEIL).unwrap();
    let img = rendre_soleil(&mut e, &g);
    let video = g.nodes().find(|n| n.kind == "texture.video").unwrap();
    assert!(e.erreur(video.id).is_some(), "la vidéo absente doit être signalée sur son nœud");
    let inattendues = erreurs_soleil(&e, &g, &[video.nom.as_str()]);
    assert!(inattendues.is_empty(), "erreurs de nœud inattendues : {inattendues:?}");
    let moyenne = luminance_moyenne(&img);
    assert!(moyenne > 3.0, "repli noir : luminance moyenne {moyenne:.1}");
    let _ = std::fs::remove_dir_all(&dossier);
}

/// Avec une vidéo du Soleil (générée), le projet se rend sans aucune erreur de nœud.
#[cfg(feature = "video")]
#[test]
fn soleil_rend_avec_la_video() {
    let Some(mut e) = moteur() else { return };
    let dossier = dossier_soleil("avec-video");
    if !soleil_genere(&dossier, "640x360", 2) {
        eprintln!("test sauté : ffmpeg indisponible");
        return;
    }
    e.set_dossier_projet(Some(&dossier));
    let g = Graph::from_json(SOLEIL).unwrap();
    let img = rendre_soleil(&mut e, &g);
    let erreurs = erreurs_soleil(&e, &g, &[]);
    assert!(erreurs.is_empty(), "erreurs de nœud : {erreurs:?}");
    let moyenne = luminance_moyenne(&img);
    assert!(moyenne > 3.0, "image noire : luminance moyenne {moyenne:.1}");
    let _ = std::fs::remove_dir_all(&dossier);
}

/// Cadence du projet Soleil en 1080p, avec une vidéo 1080p générée. Ignorée par défaut :
/// `cargo test -p projekt-engine --release mesure_de_cadence_soleil -- --ignored --nocapture`.
/// La relecture finale de l'image attend la fin des commandes GPU, comme dans la mesure du nœud vidéo.
#[cfg(feature = "video")]
#[test]
#[ignore]
fn mesure_de_cadence_soleil_1080p() {
    let Some(mut e) = moteur() else { return };
    e.set_resolution(1920, 1080);
    let dossier = dossier_soleil("cadence");
    if !soleil_genere(&dossier, "1920x1080", 4) {
        eprintln!("mesure sautée : ffmpeg indisponible");
        return;
    }
    e.set_dossier_projet(Some(&dossier));
    let g = Graph::from_json(SOLEIL).unwrap();
    let sortie = g.nodes().find(|n| n.kind == "sortie.ecran").unwrap().id;
    // Échauffement : ouverture de la vidéo, remplissage des états (rétroaction, particules).
    for k in 0..30 {
        e.evaluate(&g, k as f32 / 60.0, &[sortie]).unwrap();
    }
    let images = 300;
    let debut = std::time::Instant::now();
    for k in 0..images {
        e.evaluate(&g, (30 + k) as f32 / 60.0, &[sortie]).unwrap();
    }
    let _ = e.read_rgba8(sortie).unwrap();
    let secondes = debut.elapsed().as_secs_f64();
    eprintln!("soleil 1080p : {images} images en {secondes:.2} s, {:.1} i/s", images as f64 / secondes);
    let _ = std::fs::remove_dir_all(&dossier);
}

// Aides des nœuds `ableton.*` : un état Ableton simulé, construit par les mêmes messages
// OSC que ceux du plugin Projekt Link (`LinkState::apply`), sans réseau ni Live.

use projekt_link::LinkSnapshot;
use projekt_link_core::{Event, osc::Incoming};
use std::time::{Duration, Instant};

/// État Ableton simulé : les `messages` arrivent à leur instant (décalé de `t0`), et l'image
/// est lue à `t0 + lecture`.
pub(crate) fn ableton_simule(t0: Instant, messages: &[(Duration, Incoming)], lecture: Duration) -> LinkSnapshot {
    let mut state = projekt_link::LinkState::default();
    for (decalage, message) in messages {
        state.apply(message, t0 + *decalage);
    }
    LinkSnapshot { state, at: t0 + lecture }
}

pub(crate) fn msg_transport(playing: bool, bpm: f32, beats: f32, num: i32, den: i32) -> Incoming {
    Incoming::Event(Event::Transport { playing, bpm, beats, num, den })
}

/// Attaque d'une note (`velocity` 0 à 1).
pub(crate) fn msg_note(slot: u8, note: u8, velocity: f32) -> Incoming {
    Incoming::Event(Event::Note { slot, note, velocity, channel: 1 })
}

/// Relâchement d'une note (vélocité 0).
pub(crate) fn msg_note_off(slot: u8, note: u8) -> Incoming {
    msg_note(slot, note, 0.0)
}

pub(crate) fn msg_macro(slot: u8, index: u8, value: f32) -> Incoming {
    Incoming::Event(Event::Macro { slot, index, value })
}

pub(crate) fn msg_niveau(slot: u8, rms: f32, peak: f32) -> Incoming {
    Incoming::Event(Event::Level { slot, rms, peak })
}

/// `hello` d'un plugin Projekt Link sur un slot (présence valable 5 s).
pub(crate) fn msg_hello(slot: u8) -> Incoming {
    Incoming::Hello { slot, kind: "fx".into(), version: "0.1".into() }
}

#[test]
fn shader_wgsl_p5_a_p8_et_deux_couleurs() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let s = ajouter(&mut g, "texture.shader");
    param(
        &mut g,
        s,
        "code",
        ParamValue::Texte(
            "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(p5 + p6, p7, p8, 1.0) * 0.5 + c1 * 0.25 + c2 * 0.25; }"
                .into(),
        ),
    );
    param(&mut g, s, "p5", ParamValue::Float(0.5));
    param(&mut g, s, "p6", ParamValue::Float(0.5));
    param(&mut g, s, "p7", ParamValue::Float(1.0));
    param(&mut g, s, "p8", ParamValue::Float(0.0));
    param(&mut g, s, "c1", ParamValue::Couleur([0.0, 0.0, 1.0, 1.0]));
    param(&mut g, s, "c2", ParamValue::Couleur([0.0, 1.0, 0.0, 1.0]));
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert!(e.erreur(s).is_none(), "{:?}", e.erreur(s));
    // r = 0.5, g = 0.5 + 0.25, b = 0 + 0.25, a = 1.
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(3, 3).0, [128, 191, 64, 255]);
}

#[test]
fn shader_glsl_p5_a_p8_et_deux_couleurs() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let s = ajouter(&mut g, "texture.glsl");
    param(
        &mut g,
        s,
        "code",
        ParamValue::Texte(
            "vec4 image(vec2 uv, float t) { return vec4(p5 + p6, p7, p8, 1.0) * 0.5 + c1 * 0.25 + c2 * 0.25; }".into(),
        ),
    );
    param(&mut g, s, "p5", ParamValue::Float(0.5));
    param(&mut g, s, "p6", ParamValue::Float(0.5));
    param(&mut g, s, "p7", ParamValue::Float(1.0));
    param(&mut g, s, "p8", ParamValue::Float(0.0));
    param(&mut g, s, "c1", ParamValue::Couleur([0.0, 0.0, 1.0, 1.0]));
    param(&mut g, s, "c2", ParamValue::Couleur([0.0, 1.0, 0.0, 1.0]));
    e.evaluate(g.graph(), 0.0, &[s]).unwrap();
    assert!(e.erreur(s).is_none(), "{:?}", e.erreur(s));
    assert_eq!(e.read_rgba8(s).unwrap().get_pixel(3, 3).0, [128, 191, 64, 255]);
}

#[cfg(test)]
mod usages_tests {
    use super::moteur;
    use crate::{creer_texture, format_wgpu, usages_noeud};
    use projekt_graph::FormatTexture;

    /// Chaque format de nœud : le stockage n'est demandé que si wgpu le garantit, et la texture
    /// créée porte exactement ces usages. La liste est exhaustive (un nouveau format oblige à
    /// l'ajouter ici).
    #[test]
    fn chaque_format_de_noeud_a_les_usages_que_wgpu_accepte() {
        let Some(e) = moteur() else { return };
        for f in [FormatTexture::Rgba16Float, FormatTexture::Rgba8] {
            match f {
                FormatTexture::Rgba16Float | FormatTexture::Rgba8 => {}
            }
            let garanti = format_wgpu(f)
                .guaranteed_format_features(wgpu::Features::empty())
                .allowed_usages
                .contains(wgpu::TextureUsages::STORAGE_BINDING);
            let usages = usages_noeud(f);
            assert_eq!(usages.contains(wgpu::TextureUsages::STORAGE_BINDING), garanti, "{f:?}");
            assert!(usages.contains(wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT), "{f:?}");
            let t = creer_texture(e.device(), 16, 8, f, "test.usages");
            assert_eq!(t.texture.usage(), usages, "{f:?}");
        }
    }
}

#[test]
fn le_noeud_lourd_ressort_premier_du_cout_gpu() {
    let Some(mut e) = moteur() else { return };
    if !e.mesure_gpu_disponible() {
        eprintln!("test sauté : requêtes de temps GPU indisponibles");
        return;
    }
    e.set_resolution(512, 288);
    let mut g = History::new(Graph::new());
    let leger = ajouter(&mut g, "texture.couleur");
    let lourd = ajouter(&mut g, "texture.shader");
    let sortie = ajouter(&mut g, "sortie.ecran");
    lier(&mut g, lourd, sortie, "entree");
    let code = |n: u32| {
        format!(
            "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> {{ var a = uv.x; for (var i = 0u; i < 40000u; i = i + 1u) {{ a = sin(a * 1.0001 + uv.y) + cos(a); }} return vec4<f32>(a * 0.0 + {}.0 / 1000.0, 0.0, 0.0, 1.0); }}",
            n % 1000
        )
    };
    for i in 0..60u32 {
        param(&mut g, lourd, "code", ParamValue::Texte(code(i)));
        param(&mut g, leger, "couleur", ParamValue::Couleur([i as f32 / 60.0, 0.0, 0.0, 1.0]));
        e.evaluate(g.graph(), 0.0, &[leger, sortie]).unwrap();
        let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
    }
    e.evaluate(g.graph(), 0.0, &[leger, sortie]).unwrap();
    let couts = e.couts_gpu();
    assert!(e.gpu_image().is_some(), "aucune mesure d'image relue");
    assert!(couts.len() >= 2, "coûts : {couts:?}");
    assert_eq!(couts[0].0, lourd, "le nœud lourd doit être premier : {couts:?}");
    assert!(couts[0].1 > e.cout_gpu(leger).unwrap(), "{couts:?}");
    assert!(e.cadence_sortie() > 0.0);
}
