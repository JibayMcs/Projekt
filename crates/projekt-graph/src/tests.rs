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
    // 11 paramètres propres (code, p1 à p8, c1, c2), puis les 4 communs aux nœuds Texture.
    assert_eq!(r.get("texture.shader").unwrap().parametres.len(), 15);
    assert!(r.get("texture.shader").unwrap().entree("a").unwrap().optionnel);
    assert_eq!(r.get("valeur.lfo").unwrap().sorties[0].type_, PortType::Canaux);
    // Au moins les quatre nœuds d'origine (la liste grandit avec chaque nouveau nœud).
    assert!(r.par_categorie("Texture").len() >= 4);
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

#[test]
fn le_registre_contient_les_noeuds_du_prototype() {
    let r = registry();
    for id in ["texture.couleur", "texture.bruit", "texture.shader", "texture.mix", "sortie.ecran", "valeur.lfo"] {
        assert!(r.get(id).is_some(), "{id} absent du registre");
    }
    // Chaque définition s'enregistre une seule fois et sous son propre identifiant.
    assert_eq!(Registry::builtin().list().count(), r.list().count());
}

#[test]
fn les_noeuds_texture_portent_les_parametres_communs() {
    use crate::resolution::*;
    for def in registry().list() {
        let communs = [PARAM_RESOLUTION, PARAM_LARGEUR, PARAM_HAUTEUR, PARAM_FORMAT];
        for p in communs {
            assert_eq!(def.parametre(p).is_some(), def.produit_une_texture(), "{} / {p}", def.id);
        }
        // Le préfixe tex_ est réservé aux paramètres communs.
        for p in &def.parametres {
            assert!(!p.id.starts_with(PREFIXE_COMMUN) || communs.contains(&p.id.as_str()), "{} / {}", def.id, p.id);
        }
    }
    // La sortie relaie son entrée : pas de paramètre de texture, seulement l'écran choisi.
    let ids: Vec<&str> = registry().get("sortie.ecran").unwrap().parametres.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec!["ecran"]);
}

fn set_int(n: NodeId, p: &str, v: i32) -> Command {
    Command::SetParam { node: n, param: p.into(), value: ParamValue::Int(v) }
}

#[test]
fn resolution_heritee_de_la_premiere_entree_reliee() {
    use crate::resolution::*;
    let mut g = Graph::new();
    assert_eq!(g.resolution(), RESOLUTION_PROJET_DEFAUT);
    let a = add(&mut g, "texture.couleur");
    let b = add(&mut g, "texture.couleur");
    let m = add(&mut g, "texture.mix");
    let sh = add(&mut g, "texture.shader");
    let out = add(&mut g, "sortie.ecran");
    let taille = |g: &Graph, n| g.sortie_texture(n).map(|s| (s.largeur, s.hauteur));
    // Sans entrée : résolution du projet.
    assert_eq!(taille(&g, m), Some((1920, 1080)));
    assert_eq!(g.sortie_texture(m).unwrap().format, FormatTexture::Rgba16Float);
    assert_eq!(g.sortie_texture(out), None);
    g.apply(set_int(a, PARAM_RESOLUTION, ModeResolution::Fixee as i32)).unwrap();
    g.apply(set_int(a, PARAM_LARGEUR, 320)).unwrap();
    g.apply(set_int(a, PARAM_HAUTEUR, 200)).unwrap();
    g.apply(set_int(b, PARAM_RESOLUTION, ModeResolution::Fixee as i32)).unwrap();
    g.apply(set_int(b, PARAM_LARGEUR, 64)).unwrap();
    g.apply(set_int(b, PARAM_HAUTEUR, 64)).unwrap();
    assert_eq!(taille(&g, a), Some((320, 200)));
    // Seule b est reliée : c'est elle qui donne la résolution.
    g.apply(connect(b, m, "b")).unwrap();
    assert_eq!(taille(&g, m), Some((64, 64)));
    // a, première entrée de la définition, l'emporte dès qu'elle est reliée ; et l'héritage se propage.
    g.apply(connect(a, m, "a")).unwrap();
    g.apply(connect(m, sh, "b")).unwrap();
    assert_eq!(taille(&g, m), Some((320, 200)));
    assert_eq!(taille(&g, sh), Some((320, 200)));
    // Mode projet : ignore les entrées, suit la résolution du projet.
    g.apply(set_int(m, PARAM_RESOLUTION, ModeResolution::Projet as i32)).unwrap();
    assert_eq!(taille(&g, m), Some((1920, 1080)));
    g.apply(Command::SetResolution { resolution: [800, 600] }).unwrap();
    assert_eq!(taille(&g, m), Some((800, 600)));
    assert_eq!(taille(&g, sh), Some((800, 600)));
    // Format fixé par le nœud, non hérité.
    g.apply(set_int(m, PARAM_FORMAT, FormatTexture::Rgba8 as i32)).unwrap();
    assert_eq!(g.sortie_texture(m).unwrap().format, FormatTexture::Rgba8);
    assert_eq!(g.sortie_texture(sh).unwrap().format, FormatTexture::Rgba16Float);
}

#[test]
fn resolution_du_projet_reglable_annulable_et_enregistree() {
    use crate::resolution::*;
    let mut g = Graph::new();
    add(&mut g, "texture.bruit");
    aller_retour(&mut g, Command::SetResolution { resolution: [640, 480] });
    let avant = g.clone();
    for faux in [[0, 480], [640, COTE_MAX + 1]] {
        assert_eq!(g.apply(Command::SetResolution { resolution: faux }), Err(GraphError::ResolutionInvalide(faux)));
    }
    assert_eq!(g, avant);
    g.apply(Command::SetResolution { resolution: [640, 480] }).unwrap();
    let json = g.to_json();
    assert_eq!(Graph::from_json(&json).unwrap().resolution(), [640, 480]);
    // Un fichier sans résolution (antérieur au réglage) garde la résolution historique.
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v.as_object_mut().unwrap().remove("resolution");
    assert_eq!(Graph::from_json(&v.to_string()).unwrap().resolution(), RESOLUTION_HISTORIQUE);
    v["resolution"] = serde_json::json!([0, 10]);
    assert_eq!(Graph::from_json(&v.to_string()), Err(GraphError::ResolutionInvalide([0, 10])));
}

fn lier_param(n: NodeId, p: &str, source: NodeId, canal: &str) -> Command {
    Command::BindParam { node: n, param: p.into(), liaison: Liaison::new(source, canal) }
}

#[test]
fn liaison_commandes_et_inverses() {
    let mut g = Graph::new();
    let lfo = add(&mut g, "valeur.lfo");
    let bruit = add(&mut g, "texture.bruit");
    aller_retour(&mut g, lier_param(bruit, "echelle", lfo, "valeur"));
    // Reliaison : l'inverse restaure la précédente.
    g.apply(lier_param(bruit, "echelle", lfo, "valeur")).unwrap();
    let mut l2 = Liaison::new(lfo, "autre");
    l2.echelle = 2.0;
    l2.plage = Some([0.0, 5.0]);
    aller_retour(&mut g, Command::BindParam { node: bruit, param: "echelle".into(), liaison: l2 });
    aller_retour(&mut g, Command::UnbindParam { node: bruit, param: "echelle".into() });
    assert_eq!(
        g.apply(Command::UnbindParam { node: bruit, param: "graine".into() }),
        Err(GraphError::LiaisonIntrouvable("graine".into()))
    );
}

#[test]
fn liaison_validations() {
    let mut g = Graph::new();
    let lfo = add(&mut g, "valeur.lfo");
    let bruit = add(&mut g, "texture.bruit");
    let shader = add(&mut g, "texture.shader");
    // Le canal n'est pas vérifié à l'édition.
    g.apply(lier_param(bruit, "echelle", lfo, "inexistant")).unwrap();
    assert!(matches!(g.apply(lier_param(bruit, "inconnu", lfo, "valeur")), Err(GraphError::ParametreInconnu { .. })));
    assert!(matches!(g.apply(lier_param(shader, "code", lfo, "valeur")), Err(GraphError::ParametreNonLiable(_))));
    let maths = add(&mut g, "canaux.maths");
    assert!(matches!(g.apply(lier_param(maths, "operande", maths, "valeur")), Err(GraphError::Cycle)));
    assert!(matches!(g.apply(lier_param(bruit, "echelle", shader, "valeur")), Err(GraphError::SourceSansCanaux(_))));
    assert!(matches!(g.apply(lier_param(bruit, "echelle", NodeId(99), "valeur")), Err(GraphError::NoeudInconnu(_))));
    assert!(matches!(g.apply(lier_param(bruit, "echelle", lfo, " ")), Err(GraphError::CanalVide)));
    let mut l = Liaison::new(lfo, "valeur");
    l.echelle = f32::NAN;
    assert_eq!(g.apply(Command::BindParam { node: bruit, param: "echelle".into(), liaison: l }), Err(GraphError::NonFinie));
}

#[test]
fn liaison_cycle_refuse_et_ordre_d_evaluation() {
    let mut g = Graph::new();
    let lfo = add(&mut g, "valeur.lfo");
    let maths = add(&mut g, "canaux.maths");
    let bruit = add(&mut g, "texture.bruit");
    // lfo -> maths (lien), maths -> bruit (liaison) : bruit évalué après les deux.
    g.apply(connect(lfo, maths, "a")).unwrap();
    g.apply(lier_param(bruit, "echelle", maths, "valeur")).unwrap();
    let ordre = g.evaluation_order(&[bruit]).unwrap();
    assert_eq!(ordre, vec![lfo, maths, bruit]);
    // Une liaison qui fermerait une boucle est refusée, y compris à travers un lien.
    assert_eq!(g.apply(lier_param(lfo, "frequence", maths, "valeur")), Err(GraphError::Cycle));
    // Et un lien qui fermerait une boucle formée par une liaison aussi.
    let maths2 = add(&mut g, "canaux.maths");
    g.apply(lier_param(maths2, "operande", maths, "valeur")).unwrap();
    assert_eq!(g.apply(connect(maths2, maths, "b")), Err(GraphError::Cycle));
}

#[test]
fn liaison_suppression_de_la_source_et_inverse() {
    let mut g = Graph::new();
    let lfo = add(&mut g, "valeur.lfo");
    let bruit = add(&mut g, "texture.bruit");
    g.apply(lier_param(bruit, "echelle", lfo, "valeur")).unwrap();
    aller_retour(&mut g, Command::RemoveNode { node: lfo });
    assert!(g.node(bruit).unwrap().liaisons.contains_key("echelle"));
    // Supprimer le nœud lié puis annuler restaure aussi sa liaison.
    aller_retour(&mut g, Command::RemoveNode { node: bruit });
}

#[test]
fn liaison_json_aller_retour_et_anciens_fichiers() {
    let mut g = Graph::new();
    let lfo = add(&mut g, "valeur.lfo");
    let bruit = add(&mut g, "texture.bruit");
    g.apply(lier_param(bruit, "echelle", lfo, "valeur")).unwrap();
    let json = g.to_json();
    assert_eq!(Graph::from_json(&json).unwrap(), g);
    // Sans liaison, le champ n'est pas écrit : les fichiers restent compatibles.
    g.apply(Command::UnbindParam { node: bruit, param: "echelle".into() }).unwrap();
    assert!(!g.to_json().contains("liaisons"));
    // Un ancien fichier (sans le champ) se charge.
    let ancien = include_str!("../../../examples/v3/demo.projekt");
    assert!(!ancien.contains("liaisons"));
    Graph::from_json(ancien).unwrap();
    // Un fichier avec une liaison cyclique est refusé.
    let mut cyc = Graph::new();
    let a = add(&mut cyc, "canaux.maths");
    let b = add(&mut cyc, "canaux.maths");
    let mut v: serde_json::Value = serde_json::from_str(&cyc.to_json()).unwrap();
    let vers = |s: NodeId| serde_json::json!({"operande": {"source": s.0, "canal": "valeur", "echelle": 1.0, "decalage": 0.0}});
    v["nodes"][a.0.to_string()]["liaisons"] = vers(b);
    v["nodes"][b.0.to_string()]["liaisons"] = vers(a);
    assert!(matches!(Graph::from_json(&v.to_string()), Err(GraphError::Cycle)));
}

#[test]
fn liaison_via_history_avec_annulation() {
    let mut h = History::new(Graph::new());
    let lfo = h.apply(Command::AddNode { kind: "valeur.lfo".into(), position: [0.0; 2], nom: None }).unwrap().created.unwrap();
    let bruit = h.apply(Command::AddNode { kind: "texture.bruit".into(), position: [0.0; 2], nom: None }).unwrap().created.unwrap();
    let avant = h.graph().clone();
    h.apply(lier_param(bruit, "echelle", lfo, "valeur")).unwrap();
    assert_eq!(h.graph().node(bruit).unwrap().liaisons.len(), 1);
    h.undo().unwrap();
    assert_eq!(*h.graph(), avant);
    h.redo().unwrap();
    assert_eq!(h.graph().node(bruit).unwrap().liaisons.len(), 1);
}

// ---------------------------------------------------------------------------
// Commentaires et cadres
// ---------------------------------------------------------------------------

fn cadre(titre: &str) -> Commentaire {
    let mut c = Commentaire::nouveau(GenreCommentaire::Cadre, [10.0, 20.0], [300.0, 200.0]);
    c.titre = titre.into();
    c
}

#[test]
fn commentaires_ajout_retrait_et_inverses() {
    let mut g = Graph::new();
    let a = g.apply(Command::AddComment { commentaire: cadre("Entrée") }).unwrap();
    let id = CommentId(1);
    assert_eq!(g.commentaire(id).unwrap().titre, "Entrée");
    assert_eq!(g.next_comment_id(), CommentId(2));
    // Le forward porte l'identifiant : rejouable à l'identique.
    assert!(matches!(&a.forward, Command::RestoreComment { commentaire } if commentaire.id == id));
    // Le compteur d'identifiants n'est jamais rendu : l'annulation retire seulement le cadre.
    let b = g.apply(Command::AddComment { commentaire: cadre("Autre") }).unwrap();
    assert_eq!(g.commentaires().count(), 2);
    g.apply(b.inverse).unwrap();
    assert_eq!(g.commentaires().count(), 1);
    assert_eq!(g.next_comment_id(), CommentId(3));
    let mut modifie = g.commentaire(id).unwrap().clone();
    modifie.titre = "Renommé".into();
    modifie.position = [0.0, 0.0];
    aller_retour(&mut g, Command::UpdateComment { commentaire: modifie });
    aller_retour(&mut g, Command::RemoveComment { id });
}

#[test]
fn commentaires_invalides_refuses() {
    let mut g = Graph::new();
    let mut c = cadre("x");
    c.taille = [0.0, 10.0];
    assert_eq!(g.apply(Command::AddComment { commentaire: c }).unwrap_err(), GraphError::TailleInvalide);
    let mut c = cadre("x");
    c.position = [f32::NAN, 0.0];
    assert_eq!(g.apply(Command::AddComment { commentaire: c }).unwrap_err(), GraphError::NonFinie);
    assert_eq!(g.apply(Command::RemoveComment { id: CommentId(9) }).unwrap_err(), GraphError::CommentaireInconnu(CommentId(9)));
    let mut inconnu = cadre("x");
    inconnu.id = CommentId(5);
    assert!(g.apply(Command::UpdateComment { commentaire: inconnu }).is_err());
}

#[test]
fn commentaires_serialises_et_anciens_fichiers_lisibles() {
    let mut g = Graph::new();
    add(&mut g, "texture.bruit");
    // Sans commentaire, le JSON reste celui d'avant (rétrocompatible dans les deux sens).
    let json = g.to_json();
    assert!(!json.contains("commentaires") && !json.contains("next_comment"));
    assert_eq!(Graph::from_json(&json).unwrap(), g);
    g.apply(Command::AddComment { commentaire: cadre("Zone") }).unwrap();
    let json = g.to_json();
    assert!(json.contains("commentaires"));
    let relu = Graph::from_json(&json).unwrap();
    assert_eq!(relu, g);
    assert_eq!(relu.next_comment_id(), CommentId(2));
}

#[test]
fn commentaires_dans_un_lot_atomique() {
    let mut g = Graph::new();
    let avant = g.clone();
    let lot = Command::Batch(vec![
        Command::AddComment { commentaire: cadre("a") },
        Command::RemoveComment { id: CommentId(42) },
    ]);
    assert!(g.apply(lot).is_err());
    assert_eq!(g, avant);
}
