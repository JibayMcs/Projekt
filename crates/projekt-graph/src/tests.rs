use crate::*;

fn add(g: &mut Graph, kind: &str) -> NodeId {
    g.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], nom: None }).unwrap().created.unwrap()
}
fn c(n: NodeId, p: &str) -> (NodeId, String) {
    (n, p.to_string())
}
fn connect(a: NodeId, b: NodeId, port: &str) -> Command {
    Command::Connect { from: c(a, "sortie"), to: c(b, port) }
}
fn set(n: NodeId, p: &str, v: f32) -> Command {
    Command::SetParam { node: n, param: p.into(), value: ParamValue::Float(v) }
}

/// Applique, puis l'inverse : le graphe doit revenir à l'identique.
fn aller_retour(g: &mut Graph, cmd: Command) {
    let avant = g.clone();
    let a = g.apply(cmd).unwrap();
    assert_ne!(*g, avant);
    g.apply(a.inverse.clone()).unwrap();
    assert_eq!(*g, avant);
    g.apply(a.forward).unwrap();
    g.apply(a.inverse).unwrap();
    assert_eq!(*g, avant);
}

#[test]
fn registre_interrogeable() {
    let r = registry();
    for id in ["texture.couleur", "texture.bruit", "texture.shader", "texture.mix", "sortie.ecran", "valeur.lfo"] {
        let k = r.get(id).unwrap();
        assert!(!k.libelle.is_empty());
    }
    assert_eq!(r.get("texture.bruit").unwrap().libelle, "Bruit");
    assert_eq!(r.get("texture.shader").unwrap().parametres.len(), 5);
    assert!(r.get("texture.shader").unwrap().entree("a").unwrap().optionnel);
    assert_eq!(r.get("valeur.lfo").unwrap().sorties[0].type_, PortType::Canaux);
    assert_eq!(r.par_categorie("Texture").len(), 4);
    assert!(r.get("nimporte.quoi").is_none());
    serde_json::to_string(r).unwrap();
}

#[test]
fn ajout_et_inverse() {
    let mut g = Graph::new();
    let a = g.apply(Command::AddNode { kind: "texture.bruit".into(), position: [1.0, 2.0], nom: None }).unwrap();
    let id = a.created.unwrap();
    assert_eq!(g.node(id).unwrap().nom, "Bruit");
    assert_eq!(g.node(id).unwrap().params["echelle"], ParamValue::Float(4.0));
    g.apply(a.inverse).unwrap();
    assert!(g.node(id).is_none());
    // L'id n'est pas réutilisé.
    assert_eq!(add(&mut g, "texture.bruit"), NodeId(id.0 + 1));
}

#[test]
fn commandes_et_inverses() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.bruit");
    let m = add(&mut g, "texture.mix");
    aller_retour(&mut g, connect(n, m, "a"));
    aller_retour(&mut g, set(n, "echelle", 8.0));
    aller_retour(&mut g, Command::MoveNode { node: n, position: [10.0, 20.0] });
    aller_retour(&mut g, Command::RenameNode { node: n, nom: "Mon bruit".into() });
    g.apply(connect(n, m, "a")).unwrap();
    aller_retour(&mut g, Command::Disconnect { from: c(n, "sortie"), to: c(m, "a") });
}

#[test]
fn suppression_restaure_les_liens() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.bruit");
    let m = add(&mut g, "texture.mix");
    let s = add(&mut g, "sortie.ecran");
    g.apply(connect(n, m, "a")).unwrap();
    g.apply(connect(m, s, "entree")).unwrap();
    g.apply(set(m, "facteur", 0.9)).unwrap();
    let avant = g.clone();
    let a = g.apply(Command::RemoveNode { node: m }).unwrap();
    assert_eq!(g.links().count(), 0);
    assert!(g.node(m).is_none());
    assert!(a.touched.contains(&n) && a.touched.contains(&s));
    g.apply(a.inverse).unwrap();
    assert_eq!(g, avant);
}

#[test]
fn refus() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.bruit");
    let l = add(&mut g, "valeur.lfo");
    let m = add(&mut g, "texture.mix");
    let m2 = add(&mut g, "texture.mix");
    let rev = g.revision();
    // type de nœud inconnu
    assert!(matches!(
        g.apply(Command::AddNode { kind: "x.y".into(), position: [0.0; 2], nom: None }),
        Err(GraphError::TypeNoeudInconnu(_))
    ));
    // type incompatible
    assert!(matches!(g.apply(connect(l, m, "a")), Err(GraphError::TypesIncompatibles { .. })));
    // port inexistant et mauvais sens
    assert!(matches!(g.apply(connect(n, m, "zzz")), Err(GraphError::PortInconnu { .. })));
    assert!(matches!(
        g.apply(Command::Connect { from: c(m, "a"), to: c(n, "sortie") }),
        Err(GraphError::PortInconnu { .. })
    ));
    // nœud inconnu
    let fantome = NodeId(999);
    assert_eq!(g.apply(connect(fantome, m, "a")), Err(GraphError::NoeudInconnu(fantome)));
    assert!(g.apply(Command::RemoveNode { node: fantome }).is_err());
    assert!(g.apply(Command::MoveNode { node: fantome, position: [0.0; 2] }).is_err());
    // paramètres
    assert!(matches!(g.apply(set(n, "echelle", 1000.0)), Err(GraphError::HorsPlage(_))));
    assert!(matches!(g.apply(set(n, "echelle", f32::NAN)), Err(GraphError::NonFinie)));
    assert!(matches!(g.apply(set(n, "inexistant", 1.0)), Err(GraphError::ParametreInconnu { .. })));
    assert!(matches!(
        g.apply(Command::SetParam { node: n, param: "echelle".into(), value: ParamValue::Int(3) }),
        Err(GraphError::MauvaisTypeValeur(_))
    ));
    assert!(matches!(
        g.apply(Command::SetParam { node: n, param: "graine".into(), value: ParamValue::Int(-1) }),
        Err(GraphError::HorsPlage(_))
    ));
    assert!(matches!(g.apply(Command::RenameNode { node: n, nom: "  ".into() }), Err(GraphError::NomVide)));
    assert!(matches!(g.apply(Command::Disconnect { from: c(n, "sortie"), to: c(m, "a") }), Err(GraphError::LienIntrouvable)));
    // entrée occupée
    g.apply(connect(n, m, "a")).unwrap();
    assert!(matches!(g.apply(connect(n, m, "a")), Err(GraphError::EntreeOccupee { .. })));
    // cycle (direct et auto-lien)
    g.apply(connect(m, m2, "a")).unwrap();
    let feedback = Command::Connect { from: c(m2, "sortie"), to: c(m, "b") };
    assert_eq!(g.apply(feedback), Err(GraphError::Cycle));
    assert_eq!(g.apply(Command::Connect { from: c(m, "sortie"), to: c(m, "b") }), Err(GraphError::Cycle));
    // rien n'a bougé sauf les 2 liens valides
    assert_eq!(g.revision(), rev + 2);
    assert_eq!(g.links().count(), 2);
}

#[test]
fn lot_atomique_annule_en_cas_d_erreur() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.bruit");
    let avant = g.clone();
    let rev = g.revision();
    let r = g.apply(Command::Batch(vec![
        Command::AddNode { kind: "texture.mix".into(), position: [0.0; 2], nom: None },
        set(n, "echelle", 2.0),
        set(n, "echelle", 5000.0),
    ]));
    assert!(r.is_err());
    assert_eq!(g, avant);
    assert_eq!(g.revision(), rev);
    // Lot valide : un seul inverse annule tout.
    let a = g.apply(Command::Batch(vec![
        Command::AddNode { kind: "texture.mix".into(), position: [0.0; 2], nom: None },
        set(n, "echelle", 2.0),
    ])).unwrap();
    assert_eq!(g.revision(), rev + 1);
    assert_eq!(g.nodes().count(), 2);
    g.apply(a.inverse).unwrap();
    // Les ids ne sont jamais réutilisés : seul `next_id` diffère.
    assert!(g.nodes().eq(avant.nodes()) && g.links().eq(avant.links()));
}

#[test]
fn undo_redo() {
    let mut h = History::new(Graph::new());
    let a = h.apply(Command::AddNode { kind: "texture.bruit".into(), position: [0.0; 2], nom: None }).unwrap();
    let n = a.created.unwrap();
    let b = h.apply(Command::AddNode { kind: "texture.mix".into(), position: [0.0; 2], nom: None }).unwrap();
    let m = b.created.unwrap();
    h.apply(connect(n, m, "a")).unwrap();
    h.apply(set(n, "echelle", 9.0)).unwrap();
    let final_ = h.graph().clone();
    while h.undo().unwrap().is_some() {}
    assert_eq!(h.graph().nodes().count(), 0);
    assert!(!h.can_undo() && h.can_redo());
    while h.redo().unwrap().is_some() {}
    assert_eq!(*h.graph(), final_);
    // Une nouvelle commande vide le redo.
    h.undo().unwrap();
    h.apply(set(n, "echelle", 3.0)).unwrap();
    assert!(!h.can_redo());
    assert!(h.redo().unwrap().is_none());
}

#[test]
fn regroupement_des_gestes() {
    let mut h = History::new(Graph::new());
    let n = h.apply(Command::AddNode { kind: "texture.bruit".into(), position: [0.0; 2], nom: None }).unwrap().created.unwrap();
    // Sans groupe, pas de fusion.
    h.apply(set(n, "echelle", 1.0)).unwrap();
    h.apply(set(n, "echelle", 2.0)).unwrap();
    h.undo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().params["echelle"], ParamValue::Float(1.0));
    h.redo().unwrap();
    // Groupe : un geste, une entrée.
    h.begin_group();
    for i in 0..10 {
        h.apply(set(n, "echelle", 10.0 + i as f32)).unwrap();
        h.apply(Command::MoveNode { node: n, position: [i as f32, 0.0] }).unwrap();
    }
    h.end_group();
    assert_eq!(h.graph().node(n).unwrap().params["echelle"], ParamValue::Float(19.0));
    h.undo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().params["echelle"], ParamValue::Float(2.0));
    assert_eq!(h.graph().node(n).unwrap().position, [0.0, 0.0]);
    h.redo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().params["echelle"], ParamValue::Float(19.0));
    // Un seul undo ne touche pas l'entrée précédente.
    h.undo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().params["echelle"], ParamValue::Float(2.0));
    // Fusion par clé explicite.
    for v in [3.0, 4.0, 5.0] {
        h.apply_with_key(set(n, "echelle", v), "glisse").unwrap();
    }
    h.undo().unwrap();
    assert_eq!(h.graph().node(n).unwrap().params["echelle"], ParamValue::Float(2.0));
}

#[test]
fn pas_de_fusion_apres_undo_ou_redo() {
    let mut h = History::new(Graph::new());
    let n = h.apply(Command::AddNode { kind: "texture.bruit".into(), position: [0.0; 2], nom: None }).unwrap().created.unwrap();
    let echelle = |h: &History| h.graph().node(n).unwrap().params["echelle"].clone();
    h.apply_with_key(set(n, "echelle", 1.0), "k").unwrap();
    h.apply_with_key(set(n, "echelle", 2.0), "j").unwrap();
    h.undo().unwrap();
    assert_eq!(echelle(&h), ParamValue::Float(1.0));
    // Même clé que l'entrée devenue la dernière : une nouvelle entrée, pas une fusion.
    h.apply_with_key(set(n, "echelle", 3.0), "k").unwrap();
    h.undo().unwrap();
    assert_eq!(echelle(&h), ParamValue::Float(1.0));
    // Idem après un redo.
    h.redo().unwrap();
    h.apply_with_key(set(n, "echelle", 5.0), "k").unwrap();
    h.undo().unwrap();
    assert_eq!(echelle(&h), ParamValue::Float(3.0));
}

#[test]
fn lot_dans_historique_une_entree() {
    let mut h = History::new(Graph::new());
    h.apply_batch(vec![
        Command::AddNode { kind: "texture.bruit".into(), position: [0.0; 2], nom: None },
        Command::AddNode { kind: "texture.mix".into(), position: [0.0; 2], nom: None },
    ]).unwrap();
    assert!(h.apply_batch(vec![Command::RemoveNode { node: NodeId(1) }, Command::RemoveNode { node: NodeId(77) }]).is_err());
    assert_eq!(h.graph().nodes().count(), 2);
    h.undo().unwrap();
    assert_eq!(h.graph().nodes().count(), 0);
    assert!(h.undo().unwrap().is_none());
    h.redo().unwrap();
    assert_eq!(h.graph().nodes().count(), 2);
}

#[test]
fn revision_et_noeuds_touches() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.bruit");
    let m = add(&mut g, "texture.mix");
    let r = g.revision();
    assert_eq!(r, 2);
    g.apply(connect(n, m, "a")).unwrap();
    assert_eq!(g.revision(), r + 1);
    let a = g.apply(set(n, "echelle", 2.0)).unwrap();
    assert_eq!(a.touched, vec![n]);
    assert_eq!(g.revision(), r + 2);
}

#[test]
fn serialisation_aller_retour() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.bruit");
    let s = add(&mut g, "texture.shader");
    let e = add(&mut g, "sortie.ecran");
    g.apply(connect(n, s, "a")).unwrap();
    g.apply(connect(s, e, "entree")).unwrap();
    g.apply(Command::SetParam { node: s, param: "code".into(), value: ParamValue::Texte("// é".into()) }).unwrap();
    g.apply(set(s, "p1", 0.25)).unwrap();
    let json = g.to_json();
    assert!(json.contains("\"version\""));
    let g2 = Graph::from_json(&json).unwrap();
    assert_eq!(g, g2);
    assert_eq!(g2.to_json(), json);
    // Les ids continuent après rechargement.
    let mut g2 = g2;
    assert_eq!(add(&mut g2, "texture.mix"), NodeId(4));
    // Version future et JSON invalide
    let futur = json.replacen("\"version\": 1", "\"version\": 99", 1);
    assert_eq!(Graph::from_json(&futur), Err(GraphError::VersionNonSupportee(99)));
    assert!(matches!(Graph::from_json("{"), Err(GraphError::Json(_))));
}

#[test]
fn chargement_refuse_un_compteur_ou_un_identifiant_incoherent() {
    let mut g = Graph::new();
    add(&mut g, "texture.bruit");
    add(&mut g, "texture.mix");
    let json = g.to_json();
    // Compteur trop bas : une création écraserait un nœud existant.
    let faux = json.replacen("\"next_id\": 3", "\"next_id\": 1", 1);
    assert_ne!(faux, json);
    assert_eq!(Graph::from_json(&faux), Err(GraphError::CompteurIncoherent { suivant: 1, max: 2 }));
    // Identifiant du nœud différent de sa clé.
    let faux = json.replacen("\"id\": 2", "\"id\": 7", 1);
    assert_ne!(faux, json);
    assert_eq!(Graph::from_json(&faux), Err(GraphError::IdentifiantIncoherent(NodeId(2))));
    // Le fichier sain se recharge.
    assert!(Graph::from_json(&json).is_ok());
}

#[test]
fn nom_vide_refuse_au_chargement_et_a_la_restauration() {
    let mut g = Graph::new();
    let n = add(&mut g, "texture.bruit");
    let json = g.to_json();
    let faux = json.replacen("\"nom\": \"Bruit\"", "\"nom\": \"  \"", 1);
    assert_ne!(faux, json);
    assert_eq!(Graph::from_json(&faux), Err(GraphError::NomVide));
    let mut noeud = g.node(n).unwrap().clone();
    g.apply(Command::RemoveNode { node: n }).unwrap();
    let avant = g.clone();
    noeud.nom = String::new();
    assert_eq!(g.apply(Command::RestoreNode { node: noeud, links: vec![] }), Err(GraphError::NomVide));
    assert_eq!(g, avant);
}

#[test]
fn shader_par_defaut_au_contrat_image() {
    let k = registry().get("texture.shader").unwrap();
    let ParamValue::Texte(code) = &k.parametre("code").unwrap().defaut else { panic!("code non textuel") };
    assert!(code.contains("fn image(uv: vec2<f32>, t: f32)"));
    assert!(!code.contains("fn effet"));
}

#[test]
fn ordre_topologique() {
    let mut g = Graph::new();
    let b1 = add(&mut g, "texture.bruit");
    let b2 = add(&mut g, "texture.bruit");
    let mix = add(&mut g, "texture.mix");
    let sh = add(&mut g, "texture.shader");
    let out = add(&mut g, "sortie.ecran");
    let inutile = add(&mut g, "texture.couleur");
    g.apply(connect(b1, mix, "a")).unwrap();
    g.apply(connect(b2, mix, "b")).unwrap();
    g.apply(connect(mix, sh, "a")).unwrap();
    g.apply(connect(sh, out, "entree")).unwrap();
    let ordre = g.evaluation_order(&[out]).unwrap();
    assert_eq!(ordre, vec![b1, b2, mix, sh, out]);
    assert!(!ordre.contains(&inutile));
    let pos = |x| ordre.iter().position(|n| *n == x).unwrap();
    for l in g.links() {
        assert!(pos(l.from.node) < pos(l.to.node));
    }
    // Plusieurs sorties : pas de doublon.
    assert_eq!(g.evaluation_order(&[mix, out]).unwrap(), vec![b1, b2, mix, sh, out]);
    assert!(g.evaluation_order(&[NodeId(500)]).is_err());
    assert!(g.evaluation_order(&[]).unwrap().is_empty());
}
