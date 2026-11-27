use projekt_graph::{Command, Graph, History, NodeId, ParamValue};

use crate::Engine;

/// Moteur headless. Sans adaptateur GPU, le test échoue, sauf si `PROJEKT_SANS_GPU=1`
/// (machine sans GPU) : le test est alors sauté explicitement (`None`).
fn moteur() -> Option<Engine> {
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

fn ajouter(g: &mut History, kind: &str) -> NodeId {
    g.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], nom: None }).unwrap().created.unwrap()
}

fn param(g: &mut History, node: NodeId, p: &str, v: ParamValue) {
    g.apply(Command::SetParam { node, param: p.into(), value: v }).unwrap();
}

fn lier(g: &mut History, de: NodeId, vers: NodeId, port: &str) {
    g.apply(Command::Connect { from: (de, "sortie".into()), to: (vers, port.into()) }).unwrap();
}

fn supprimer_lien(g: &mut History, de: NodeId, vers: NodeId, port: &str) {
    g.apply(Command::Disconnect { from: (de, "sortie".into()), to: (vers, port.into()) }).unwrap();
}

fn proche(a: u8, b: u8) -> bool {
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
fn mix_a_un_demi() {
    let Some(mut e) = moteur() else { return };
    let mut g = History::new(Graph::new());
    let a = ajouter(&mut g, "texture.couleur");
    let b = ajouter(&mut g, "texture.couleur");
    param(&mut g, a, "couleur", ParamValue::Couleur([1.0, 0.0, 0.0, 1.0]));
    param(&mut g, b, "couleur", ParamValue::Couleur([0.0, 0.0, 1.0, 1.0]));
    let m = ajouter(&mut g, "texture.mix");
    lier(&mut g, a, m, "a");
    lier(&mut g, b, m, "b");
    e.evaluate(g.graph(), 0.0, &[m]).unwrap();
    let img = e.read_rgba8(m).unwrap();
    for p in img.pixels() {
        assert!(proche(p.0[0], 128) && p.0[1] == 0 && proche(p.0[2], 128) && p.0[3] == 255, "{:?}", p.0);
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
