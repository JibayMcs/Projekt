//! Tests d'intégration : un vrai client rmcp (HTTP streamable) appelle chaque outil d'un
//! serveur branché sur un hôte en mémoire (graphe et History réels, rendu headless si GPU).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use projekt_engine::Engine;
use projekt_graph::{Command, Graph, History, NodeId, registry};
use projekt_mcp::{
    CommandeMcp, DemandeApercu, DemandeCadrage, DemandeTransport, EtatApercu, EtatGraphe, ErreurCommande, ErreurNoeud, Hote, Moment, NoeudCanaux,
    RapportErreurs, ResultatHistorique, ResultatLot, ServeurMcp, annuler_depuis_mcp, appliquer_commandes, demarrer,
    png_borne, refaire_depuis_mcp, rapport_canaux,
};
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, CallToolResult, ClientConfig, ContentBlock};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::{Value, json};

/// Hôte en mémoire : le graphe est un `History` réel, le rendu un moteur headless.
struct HoteMemoire {
    history: History,
    engine: Option<Engine>,
    info_gpu: String,
    /// Fichier du projet courant (cible de `save_project` sans chemin).
    chemin: Option<PathBuf>,
    /// Dossier des exemples (`list_examples`, `open_example`), absent par défaut.
    exemples: Option<PathBuf>,
    /// Mode d'aperçu et pause simulés (`set_preview_mode`).
    apercu: EtatApercu,
}

/// Modes d'aperçu acceptés par l'hôte réel (projekt-app), dans l'ordre de la barre d'outils.
const MODES_APERCU: [&str; 4] = ["tous", "sortie", "survol", "fige"];

impl HoteMemoire {
    fn nouveau() -> Self {
        let (engine, info_gpu) = match Engine::new_headless() {
            Ok(mut e) => {
                e.set_resolution(64, 36);
                (Some(e), String::new())
            }
            Err(err) if std::env::var("PROJEKT_SANS_GPU").is_ok_and(|v| v == "1") => {
                (None, format!("rendu indisponible (PROJEKT_SANS_GPU=1) : {err}"))
            }
            Err(err) => panic!("aucun adaptateur GPU ({err}) ; définir PROJEKT_SANS_GPU=1 pour sauter le rendu"),
        };
        let apercu = EtatApercu { mode: "survol".into(), modes: MODES_APERCU.iter().map(|m| m.to_string()).collect(), pause: false };
        Self { history: History::new(Graph::new()), engine, info_gpu, chemin: None, exemples: None, apercu }
    }

    fn evaluer(&mut self) -> Result<(), String> {
        let Some(e) = self.engine.as_mut() else { return Err(self.info_gpu.clone()) };
        let ids: Vec<NodeId> = self.history.graph().nodes().map(|n| n.id).collect();
        e.evaluate(self.history.graph(), 0.0, &ids).map(|_| ()).map_err(|e| e.to_string())
    }

    fn etat_historique(&self, effectue: bool) -> ResultatHistorique {
        ResultatHistorique {
            effectue,
            peut_annuler: self.history.can_undo(),
            peut_refaire: self.history.can_redo(),
            revision: self.history.graph().revision(),
        }
    }
}

impl Hote for HoteMemoire {
    fn graphe(&mut self) -> EtatGraphe {
        EtatGraphe {
            chemin: self.chemin.clone(),
            graphe: self.history.graph().clone(),
            composant_courant: None,
            peut_annuler: self.history.can_undo(),
            peut_refaire: self.history.can_redo(),
        }
    }

    fn appliquer(&mut self, commandes: Vec<CommandeMcp>) -> Result<ResultatLot, Vec<ErreurCommande>> {
        appliquer_commandes(&mut self.history, commandes)
    }

    fn erreurs(&mut self) -> RapportErreurs {
        if let Err(note) = self.evaluer() {
            return RapportErreurs { erreurs: vec![], note: Some(note) };
        }
        let e = self.engine.as_ref().unwrap();
        let erreurs = self
            .history
            .graph()
            .nodes()
            .filter_map(|n| {
                e.erreur(n.id).map(|m| ErreurNoeud {
                    noeud: n.id.0,
                    kind: n.kind.clone(),
                    nom: n.nom.clone(),
                    message: m.to_string(),
                })
            })
            .collect();
        RapportErreurs { erreurs, note: None }
    }

    fn snapshot(&mut self, noeud: Option<NodeId>, taille_max: u32) -> Result<Vec<u8>, String> {
        self.evaluer().map_err(|m| format!("snapshot impossible : {m}"))?;
        let g = self.history.graph();
        let id = match noeud {
            Some(id) => id,
            None => {
                let sortie = g.nodes().find(|n| n.kind == "sortie.ecran").ok_or("aucun nœud de sortie dans le graphe")?;
                g.links().find(|l| l.to.node == sortie.id).map(|l| l.from.node).ok_or("la sortie n'est reliée à rien")?
            }
        };
        let img = self.engine.as_ref().unwrap().read_rgba8(id).map_err(|e| e.to_string())?;
        png_borne(&img, taille_max)
    }

    fn annuler(&mut self, force: bool) -> Result<ResultatHistorique, String> {
        let fait = annuler_depuis_mcp(&mut self.history, force)?;
        Ok(self.etat_historique(fait))
    }

    fn refaire(&mut self, force: bool) -> Result<ResultatHistorique, String> {
        let fait = refaire_depuis_mcp(&mut self.history, force)?;
        Ok(self.etat_historique(fait))
    }

    fn canaux(&mut self, noeuds: Option<Vec<NodeId>>) -> Result<Vec<NoeudCanaux>, String> {
        self.evaluer().map_err(|m| format!("canaux indisponibles : {m}"))?;
        let e = self.engine.as_ref().unwrap();
        rapport_canaux(self.history.graph(), noeuds.as_deref(), |n| e.canaux(n).to_vec())
    }

    fn enregistrer(&mut self, chemin: Option<PathBuf>, _ecraser: bool) -> Result<PathBuf, String> {
        let cible = chemin.or_else(|| self.chemin.clone()).ok_or("le projet n'a pas de fichier")?;
        std::fs::write(&cible, self.history.graph().to_json()).map_err(|e| e.to_string())?;
        self.chemin = Some(cible.clone());
        Ok(cible)
    }

    fn ouvrir(&mut self, chemin: PathBuf) -> Result<PathBuf, String> {
        let texte = std::fs::read_to_string(&chemin).map_err(|e| format!("lecture de {} : {e}", chemin.display()))?;
        let g = Graph::from_json(&texte).map_err(|e| e.to_string())?;
        self.history = History::new(g);
        self.chemin = Some(chemin.clone());
        Ok(chemin)
    }

    fn ableton(&mut self) -> Option<Value> {
        Some(json!({ "tempo": 120.0 }))
    }

    /// Rendu à part : un moteur neuf, comme l'hôte réel, sans toucher au moteur visible.
    fn snapshot_a(&mut self, d: DemandeCadrage) -> Result<Vec<u8>, String> {
        let mut e = Engine::new_headless().map_err(|err| format!("rendu impossible : {err}"))?;
        e.set_resolution(64, 36);
        let g = self.history.graph();
        let cible = match d.noeud {
            Some(n) => n,
            None => g.nodes().find(|n| n.kind == "sortie.ecran").map(|n| n.id).ok_or("aucun nœud de sortie")?,
        };
        let temps = match d.moment {
            Moment::Temps(t) => t,
            Moment::Position(p) => (p * 60.0 / 120.0) as f32,
        };
        e.evaluate(g, temps, &[cible]).map_err(|err| err.to_string())?;
        let img = e.read_rgba8(cible).map_err(|err| err.to_string())?;
        png_borne(&img, d.taille_max)
    }

    /// Le transport est un écho ici : le moteur réel (`audio.lecteur`) est testé à part.
    fn transport(&mut self, d: DemandeTransport) -> Result<Value, String> {
        Ok(json!({ "noeud": d.noeud.0, "action": d.action.commande(), "position": d.position }))
    }

    fn dossier_exemples(&self) -> Option<PathBuf> {
        self.exemples.clone()
    }

    /// Même règle que l'hôte réel : un mode inconnu est refusé et rien ne change.
    fn apercu(&mut self, d: DemandeApercu) -> Result<EtatApercu, String> {
        let mut prochain = self.apercu.clone();
        if let Some(nom) = d.mode {
            if !MODES_APERCU.contains(&nom.as_str()) {
                return Err(format!("mode d'aperçu inconnu « {nom} » (valeurs : {})", MODES_APERCU.join(", ")));
            }
            prochain.mode = nom;
        }
        if let Some(pause) = d.pause {
            prochain.pause = pause;
        }
        self.apercu = prochain.clone();
        Ok(prochain)
    }
}

/// Un hôte sans Ableton (comportement par défaut du trait).
struct HoteSansAbleton(HoteMemoire);
impl Hote for HoteSansAbleton {
    fn graphe(&mut self) -> EtatGraphe {
        self.0.graphe()
    }
    fn appliquer(&mut self, c: Vec<CommandeMcp>) -> Result<ResultatLot, Vec<ErreurCommande>> {
        self.0.appliquer(c)
    }
    fn erreurs(&mut self) -> RapportErreurs {
        self.0.erreurs()
    }
    fn snapshot(&mut self, n: Option<NodeId>, t: u32) -> Result<Vec<u8>, String> {
        self.0.snapshot(n, t)
    }
    fn annuler(&mut self, force: bool) -> Result<ResultatHistorique, String> {
        self.0.annuler(force)
    }
    fn refaire(&mut self, force: bool) -> Result<ResultatHistorique, String> {
        self.0.refaire(force)
    }
    fn canaux(&mut self, n: Option<Vec<NodeId>>) -> Result<Vec<NoeudCanaux>, String> {
        self.0.canaux(n)
    }
    fn enregistrer(&mut self, c: Option<PathBuf>, ecraser: bool) -> Result<PathBuf, String> {
        self.0.enregistrer(c, ecraser)
    }
    fn ouvrir(&mut self, c: PathBuf) -> Result<PathBuf, String> {
        self.0.ouvrir(c)
    }
}

struct Banc {
    client: rmcp::service::RunningService<rmcp::RoleClient, ClientConfig>,
    _serveur: ServeurMcp,
    arret: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    gpu: bool,
}

impl Drop for Banc {
    fn drop(&mut self) {
        self.arret.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

async fn banc(sans_ableton: bool) -> Banc {
    banc_avec(sans_ableton, |_| {}).await
}

/// Comme [`banc`], avec `preparer` appliqué au graphe avant le premier appel : une modification
/// faite ainsi a l'origine de l'utilisateur (elle n'est pas passée par le MCP).
async fn banc_avec(sans_ableton: bool, preparer: impl FnOnce(&mut History) + Send + 'static) -> Banc {
    banc_hote(sans_ableton, move |h| preparer(&mut h.history)).await
}

/// Comme [`banc`], avec `configurer` appliqué à l'hôte en mémoire (historique, dossier des exemples...).
async fn banc_hote(sans_ableton: bool, configurer: impl FnOnce(&mut HoteMemoire) + Send + 'static) -> Banc {
    let (serveur, pont) = demarrer(0).expect("serveur MCP");
    let arret = Arc::new(AtomicBool::new(false));
    let (tx_gpu, rx_gpu) = std::sync::mpsc::channel();
    let a = arret.clone();
    let thread = std::thread::spawn(move || {
        let mut hote = HoteMemoire::nouveau();
        configurer(&mut hote);
        tx_gpu.send(hote.engine.is_some()).unwrap();
        let mut hote: Box<dyn Hote> = if sans_ableton { Box::new(HoteSansAbleton(hote)) } else { Box::new(hote) };
        while !a.load(Ordering::SeqCst) {
            pont.traiter_une(hote.as_mut(), Duration::from_millis(20));
        }
    });
    let gpu = rx_gpu.recv().unwrap();
    let transport =
        StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig::with_uri(serveur.url()));
    let client = ClientConfig::default().serve(transport).await.expect("client MCP");
    Banc { client, _serveur: serveur, arret, thread: Some(thread), gpu }
}

async fn appeler(b: &Banc, outil: &str, args: Value) -> CallToolResult {
    let mut p = CallToolRequestParams::new(outil.to_string());
    if let Value::Object(m) = args {
        p = p.with_arguments(m);
    }
    b.client.call_tool(p).await.unwrap_or_else(|e| panic!("{outil} : {e}"))
}

fn json_de(r: &CallToolResult) -> Value {
    match &r.content[0] {
        ContentBlock::Text(t) => serde_json::from_str(&t.text).unwrap_or_else(|_| panic!("JSON attendu : {}", t.text)),
        autre => panic!("texte attendu, reçu {autre:?}"),
    }
}

fn est_erreur(r: &CallToolResult) -> bool {
    r.is_error == Some(true)
}

/// Le reveil est appelé à chaque requête (il réveille l'interface, même réduite), et `get_graph`
/// renvoie le fichier du projet et l'identifiant du processus, pour qu'un client sache à quelle
/// instance il parle.
#[tokio::test(flavor = "multi_thread")]
async fn le_reveil_est_appele_et_get_graph_dit_projet_et_processus() {
    let reveils = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let compte = reveils.clone();
    let reveil: projekt_mcp::Reveil = Arc::new(move || {
        compte.fetch_add(1, Ordering::SeqCst);
    });
    let (serveur, pont) = projekt_mcp::demarrer_avec_reveil(0, reveil).expect("serveur MCP");
    let arret = Arc::new(AtomicBool::new(false));
    let a = arret.clone();
    let thread = std::thread::spawn(move || {
        let mut hote = HoteMemoire::nouveau();
        hote.chemin = Some(PathBuf::from("/tmp/essai.projekt"));
        while !a.load(Ordering::SeqCst) {
            pont.traiter_une(&mut hote, Duration::from_millis(20));
        }
    });
    let transport =
        StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig::with_uri(serveur.url()));
    let client = ClientConfig::default().serve(transport).await.expect("client MCP");
    let b = Banc { client, _serveur: serveur, arret, thread: Some(thread), gpu: true };
    let r = json_de(&appeler(&b, "get_graph", json!({})).await);
    assert_eq!(r["projet"], json!("/tmp/essai.projekt"));
    assert_eq!(r["pid"], json!(std::process::id()));
    assert!(reveils.load(Ordering::SeqCst) >= 1, "le réveil n'a pas été appelé");
}

async fn graphe(b: &Banc) -> Value {
    json_de(&appeler(b, "get_graph", json!({})).await)["graphe"].clone()
}

fn nb_noeuds(g: &Value) -> usize {
    g["nodes"].as_object().map_or(0, |m| m.len())
}

const WGSL_OK: &str = "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(1.0, 0.0, 1.0, 1.0); }";

#[tokio::test(flavor = "multi_thread")]
async fn liste_les_outils() {
    let b = banc(false).await;
    let noms: Vec<String> = b.client.list_all_tools().await.unwrap().into_iter().map(|t| t.name.to_string()).collect();
    for attendu in [
        "describe_capabilities", "get_graph", "apply_commands", "arrange_nodes", "create_shader", "get_errors", "snapshot", "undo",
        "redo", "get_ableton", "get_canaux", "save_project", "open_project", "describe_node", "set_params", "connect",
        "disconnect", "group_nodes", "ungroup", "expose_param", "list_examples", "open_example", "snapshot_at", "transport",
        "create_scene_3d", "set_preview_mode", "get_performance",
    ] {
        assert!(noms.iter().any(|n| n == attendu), "outil manquant : {attendu} dans {noms:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn describe_capabilities_vient_du_registre() {
    let b = banc(false).await;
    let r = json_de(&appeler(&b, "describe_capabilities", json!({})).await);
    let types = r["types_de_noeuds"].as_array().unwrap();
    assert_eq!(types.len(), registry().list().count());
    let shader = types.iter().find(|t| t["id"] == "texture.shader").expect("texture.shader");
    assert_eq!(shader["categorie"], "Texture");
    assert!(shader["parametres"].as_array().unwrap().iter().any(|p| p["id"] == "code"));
    assert!(shader["entrees"].as_array().unwrap().iter().any(|p| p["nom"] == "a"));
    assert!(r["commandes"]["ajouter_noeud"].is_object());
}

#[tokio::test(flavor = "multi_thread")]
async fn get_graph_graphe_vide() {
    let b = banc(false).await;
    let r = json_de(&appeler(&b, "get_graph", json!({})).await);
    assert_eq!(nb_noeuds(&r["graphe"]), 0);
    assert!(r["composant_courant"].is_null());
    assert_eq!(r["peut_annuler"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn apply_commands_cree_relie_et_regle() {
    let b = banc(false).await;
    let r = appeler(
        &b,
        "apply_commands",
        json!({"commandes": [
            {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c", "params": {"couleur": [1.0, 0.0, 0.2, 1.0]}},
            {"op": "ajouter_noeud", "kind": "sortie.ecran", "ref": "s", "position": [200.0, 0.0]},
            {"op": "relier", "de": {"noeud": "c", "port": "sortie"}, "vers": {"noeud": "s", "port": "entree"}},
            {"op": "regler_parametre", "noeud": "c", "param": "couleur", "valeur": [0.0, 1.0, 0.0, 1.0]},
            {"op": "renommer_noeud", "noeud": "c", "nom": "Fond"}
        ]}),
    )
    .await;
    assert!(!est_erreur(&r), "{r:?}");
    let j = json_de(&r);
    assert_eq!(j["applique"], true);
    let ids = j["ids_crees"].as_array().unwrap();
    assert_eq!(ids.len(), 2);
    assert_eq!(ids[0]["ref"], "c");
    let g = graphe(&b).await;
    assert_eq!(nb_noeuds(&g), 2);
    let c = &g["nodes"][ids[0]["id"].as_u64().unwrap().to_string()];
    assert_eq!(c["nom"], "Fond");
    assert_eq!(c["params"]["couleur"], json!({"Couleur": [0.0, 1.0, 0.0, 1.0]}));
    assert_eq!(g["links"].as_array().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn apply_commands_est_atomique() {
    let b = banc(false).await;
    let r = appeler(
        &b,
        "apply_commands",
        json!({"commandes": [
            {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c"},
            {"op": "regler_parametre", "noeud": "c", "param": "inexistant", "valeur": 1.0},
            {"op": "ajouter_noeud", "kind": "type.inconnu"},
            {"op": "relier", "de": {"noeud": "c", "port": "sortie"}, "vers": {"noeud": 999, "port": "entree"}}
        ]}),
    )
    .await;
    assert!(est_erreur(&r));
    let j = json_de(&r);
    assert_eq!(j["applique"], false);
    let indices: Vec<u64> = j["erreurs"].as_array().unwrap().iter().map(|e| e["index"].as_u64().unwrap()).collect();
    assert_eq!(indices, vec![1, 2, 3]);
    // Rien n'a été appliqué, pas même la commande valide, et rien à annuler.
    let tout = json_de(&appeler(&b, "get_graph", json!({})).await);
    assert_eq!(nb_noeuds(&tout["graphe"]), 0);
    assert_eq!(tout["peut_annuler"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn valeur_hors_plage_refusee() {
    let b = banc(false).await;
    let r = appeler(
        &b,
        "apply_commands",
        json!({"commandes": [{"op": "ajouter_noeud", "kind": "texture.couleur", "params": {"couleur": "rouge"}}]}),
    )
    .await;
    assert!(est_erreur(&r));
    assert_eq!(nb_noeuds(&graphe(&b).await), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn modulation_liee_puis_deliee() {
    let b = banc(false).await;
    let r = json_de(
        &appeler(
            &b,
            "apply_commands",
            json!({"commandes": [
                {"op": "ajouter_noeud", "kind": "valeur.lfo", "ref": "l"},
                {"op": "ajouter_noeud", "kind": "texture.bruit", "ref": "n"},
                {"op": "lier_modulation", "noeud": "n", "param": "echelle", "source": "l", "canal": "valeur", "echelle": 2.0}
            ]}),
        )
        .await,
    );
    assert_eq!(r["applique"], true, "{r}");
    let g = graphe(&b).await;
    let n = g["nodes"].as_object().unwrap().values().find(|n| n["kind"] == "texture.bruit").unwrap();
    assert_eq!(n["liaisons"]["echelle"]["canal"], "valeur");
    let r = json_de(
        &appeler(
            &b,
            "apply_commands",
            json!({"commandes": [{"op": "delier_modulation", "noeud": n["id"], "param": "echelle"}]}),
        )
        .await,
    );
    assert_eq!(r["applique"], true);
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_et_redo_annulent_un_lot_entier() {
    let b = banc(false).await;
    appeler(
        &b,
        "apply_commands",
        json!({"commandes": [
            {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c"},
            {"op": "ajouter_noeud", "kind": "sortie.ecran", "ref": "s"},
            {"op": "relier", "de": {"noeud": "c", "port": "sortie"}, "vers": {"noeud": "s", "port": "entree"}}
        ]}),
    )
    .await;
    assert_eq!(nb_noeuds(&graphe(&b).await), 2);

    let u = json_de(&appeler(&b, "undo", json!({})).await);
    assert_eq!(u["effectue"], true);
    assert_eq!(u["peut_refaire"], true);
    assert_eq!(nb_noeuds(&graphe(&b).await), 0);

    let r = json_de(&appeler(&b, "redo", json!({})).await);
    assert_eq!(r["effectue"], true);
    let g = graphe(&b).await;
    assert_eq!(nb_noeuds(&g), 2);
    assert_eq!(g["links"].as_array().unwrap().len(), 1);

    // Plus rien à refaire.
    appeler(&b, "undo", json!({})).await;
    appeler(&b, "redo", json!({})).await;
    let encore = json_de(&appeler(&b, "redo", json!({})).await);
    assert_eq!(encore["effectue"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_sans_historique() {
    let b = banc(false).await;
    let u = json_de(&appeler(&b, "undo", json!({})).await);
    assert_eq!(u["effectue"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn create_shader_wgsl_valide_et_invalide() {
    let b = banc(false).await;
    let ok = appeler(&b, "create_shader", json!({"langage": "wgsl", "code": WGSL_OK, "nom": "Magenta"})).await;
    assert!(!est_erreur(&ok), "{ok:?}");
    let ok = json_de(&ok);
    assert_eq!(ok["cree"], true);
    assert!(ok["erreur"].is_null(), "{ok}");
    let g = graphe(&b).await;
    let noeud = &g["nodes"][ok["id"].as_u64().unwrap().to_string()];
    assert_eq!(noeud["kind"], "texture.shader");
    assert_eq!(noeud["nom"], "Magenta");
    assert_eq!(noeud["params"]["code"], json!({"Texte": WGSL_OK}));

    let ko = json_de(&appeler(&b, "create_shader", json!({"langage": "wgsl", "code": "fn image( {"})).await);
    assert_eq!(ko["cree"], true);
    if b.gpu {
        assert!(ko["erreur"].as_str().is_some_and(|e| !e.is_empty()), "erreur de compilation attendue : {ko}");
    } else {
        assert!(ko["note"].is_string(), "{ko}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn create_shader_glsl() {
    let b = banc(false).await;
    let j = json_de(
        &appeler(
            &b,
            "create_shader",
            json!({"langage": "glsl", "code": "vec4 image(vec2 uv, float t) { return vec4(uv, 0.0, 1.0); }"}),
        )
        .await,
    );
    assert_eq!(j["cree"], true);
    assert!(j["erreur"].is_null(), "{j}");
    let g = graphe(&b).await;
    assert_eq!(g["nodes"][j["id"].as_u64().unwrap().to_string()]["kind"], "texture.glsl");
}

#[tokio::test(flavor = "multi_thread")]
async fn get_errors_rapporte_par_noeud() {
    let b = banc(false).await;
    let vide = json_de(&appeler(&b, "get_errors", json!({})).await);
    assert!(vide["erreurs"].as_array().unwrap().is_empty());
    let ko = json_de(&appeler(&b, "create_shader", json!({"langage": "wgsl", "code": "pas du wgsl"})).await);
    let r = json_de(&appeler(&b, "get_errors", json!({})).await);
    if b.gpu {
        let e = r["erreurs"].as_array().unwrap();
        assert_eq!(e.len(), 1, "{r}");
        assert_eq!(e[0]["noeud"], ko["id"]);
        assert_eq!(e[0]["kind"], "texture.shader");
    } else {
        assert!(r["note"].is_string());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn snapshot_renvoie_une_image_png_bornee() {
    let b = banc(false).await;
    let j = json_de(
        &appeler(
            &b,
            "apply_commands",
            json!({"commandes": [
                {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c", "params": {"couleur": [1.0, 0.0, 0.0, 1.0]}},
                {"op": "ajouter_noeud", "kind": "sortie.ecran", "ref": "s"},
                {"op": "relier", "de": {"noeud": "c", "port": "sortie"}, "vers": {"noeud": "s", "port": "entree"}}
            ]}),
        )
        .await,
    );
    let id = j["ids_crees"][0]["id"].as_u64().unwrap();
    if !b.gpu {
        let r = appeler(&b, "snapshot", json!({"noeud": id})).await;
        assert!(est_erreur(&r));
        let m = json_de(&r)["erreur"].as_str().unwrap().to_string();
        assert!(m.contains("snapshot impossible"), "{m}");
        return;
    }
    for (args, largeur_max) in [(json!({"noeud": id}), 64), (json!({}), 64), (json!({"noeud": id, "taille_max": 16}), 16)] {
        let r = appeler(&b, "snapshot", args).await;
        assert!(!est_erreur(&r), "{r:?}");
        let ContentBlock::Image(img) = &r.content[0] else { panic!("image attendue : {:?}", r.content[0]) };
        assert_eq!(img.mime_type, "image/png");
        use base64::Engine as _;
        let octets = base64::engine::general_purpose::STANDARD.decode(&img.data).unwrap();
        let png = image::load_from_memory(&octets).unwrap().to_rgba8();
        assert_eq!(png.width().max(png.height()), largeur_max);
        assert_eq!(png.get_pixel(0, 0).0, [255, 0, 0, 255]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn snapshot_sans_sortie_est_une_erreur_claire() {
    let b = banc(false).await;
    let r = appeler(&b, "snapshot", json!({})).await;
    assert!(est_erreur(&r));
    assert!(json_de(&r)["erreur"].as_str().is_some_and(|m| !m.is_empty()));
}

#[tokio::test(flavor = "multi_thread")]
async fn get_ableton_disponible_ou_non() {
    let b = banc(false).await;
    let j = json_de(&appeler(&b, "get_ableton", json!({})).await);
    assert_eq!(j["disponible"], true);
    assert_eq!(j["ableton"]["tempo"], 120.0);

    let b = banc(true).await;
    let j = json_de(&appeler(&b, "get_ableton", json!({})).await);
    assert_eq!(j["disponible"], false);
}

#[test]
fn port_par_defaut_et_variable() {
    assert_eq!(projekt_mcp::PORT_DEFAUT, 47811);
    assert_eq!(projekt_mcp::port_depuis(None), 47811);
    assert_eq!(projekt_mcp::port_depuis(Some("5000")), 5000);
    assert_eq!(projekt_mcp::port_depuis(Some("pas un port")), 47811);
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_refuse_un_geste_de_l_utilisateur_sans_force() {
    let b = banc_avec(false, |h| {
        h.apply(Command::AddNode { kind: "texture.couleur".into(), position: [0.0, 0.0], nom: None }).unwrap();
    })
    .await;
    assert_eq!(nb_noeuds(&graphe(&b).await), 1);
    let r = appeler(&b, "undo", json!({})).await;
    assert!(est_erreur(&r), "{r:?}");
    let msg = json_de(&r)["erreur"].as_str().unwrap_or_default().to_string();
    assert!(msg.contains("utilisateur") && msg.contains("force=true"), "{msg}");
    assert_eq!(nb_noeuds(&graphe(&b).await), 1, "rien n'a été annulé");
    let forcee = json_de(&appeler(&b, "undo", json!({"force": true})).await);
    assert_eq!(forcee["effectue"], true, "{forcee}");
    assert_eq!(nb_noeuds(&graphe(&b).await), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn undo_et_redo_annulent_une_modification_du_mcp_sans_force() {
    let b = banc(false).await;
    appeler(&b, "apply_commands", json!({"commandes": [{"op": "ajouter_noeud", "kind": "texture.couleur"}]})).await;
    let annule = json_de(&appeler(&b, "undo", json!({})).await);
    assert_eq!(annule["effectue"], true, "{annule}");
    assert_eq!(nb_noeuds(&graphe(&b).await), 0);
    let retabli = json_de(&appeler(&b, "redo", json!({})).await);
    assert_eq!(retabli["effectue"], true, "{retabli}");
    assert_eq!(nb_noeuds(&graphe(&b).await), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn get_canaux_lit_les_noeuds_canaux_et_refuse_les_autres() {
    let b = banc(false).await;
    let j = json_de(
        &appeler(
            &b,
            "apply_commands",
            json!({"commandes": [
                {"op": "ajouter_noeud", "kind": "valeur.lfo", "ref": "lfo", "nom": "LFO grave"},
                {"op": "ajouter_noeud", "kind": "audio.analyse", "ref": "an", "nom": "Analyse"},
                {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c"}
            ]}),
        )
        .await,
    );
    let (lfo, analyse, couleur) = (
        j["ids_crees"][0]["id"].as_u64().unwrap(),
        j["ids_crees"][1]["id"].as_u64().unwrap(),
        j["ids_crees"][2]["id"].as_u64().unwrap(),
    );
    if !b.gpu {
        assert!(est_erreur(&appeler(&b, "get_canaux", json!({})).await));
        return;
    }
    let r = json_de(&appeler(&b, "get_canaux", json!({})).await);
    let noeuds = r["noeuds"].as_array().unwrap();
    assert_eq!(noeuds.len(), 2, "seuls les nœuds Canaux sont listés : {r}");
    let lfo_n = noeuds.iter().find(|n| n["id"] == lfo).expect("LFO listé");
    assert_eq!(lfo_n["nom"], "LFO grave");
    assert_eq!(lfo_n["kind"], "valeur.lfo");
    assert_eq!(lfo_n["canaux"][0]["nom"], "valeur");
    assert!(lfo_n["canaux"][0]["valeur"].is_number(), "{lfo_n}");
    // audio.analyse est listé, mais n'a de canaux qu'avec une entrée audio ouverte.
    let analyse_n = noeuds.iter().find(|n| n["id"] == analyse).expect("analyse listé");
    assert_eq!(analyse_n["nom"], "Analyse");
    assert!(analyse_n["canaux"].is_array());
    let seul = json_de(&appeler(&b, "get_canaux", json!({"noeuds": [lfo]})).await);
    assert_eq!(seul["noeuds"].as_array().unwrap().len(), 1);
    assert!(est_erreur(&appeler(&b, "get_canaux", json!({"noeuds": [couleur]})).await));
    assert!(est_erreur(&appeler(&b, "get_canaux", json!({"noeuds": [999999]})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn snapshot_d_un_noeud_non_relie_renvoie_une_image() {
    let b = banc(false).await;
    let j = json_de(
        &appeler(&b, "apply_commands", json!({"commandes": [{"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c", "params": {"couleur": [0.0, 1.0, 0.0, 1.0]}}]}))
            .await,
    );
    let id = j["ids_crees"][0]["id"].as_u64().unwrap();
    if !b.gpu {
        return;
    }
    let r = appeler(&b, "snapshot", json!({"noeud": id, "taille_max": 16})).await;
    assert!(!est_erreur(&r), "{r:?}");
    let ContentBlock::Image(img) = &r.content[0] else { panic!("image attendue : {:?}", r.content[0]) };
    use base64::Engine as _;
    let octets = base64::engine::general_purpose::STANDARD.decode(&img.data).unwrap();
    let png = image::load_from_memory(&octets).unwrap().to_rgba8();
    assert_eq!(png.get_pixel(0, 0).0, [0, 255, 0, 255]);
}

#[tokio::test(flavor = "multi_thread")]
async fn save_project_et_open_project_passent_par_le_fichier() {
    let dossier = std::env::temp_dir().join(format!("projekt-mcp-enregistrer-{}", std::process::id()));
    std::fs::create_dir_all(&dossier).unwrap();
    let fichier = dossier.join("projet.projekt");
    let b = banc(false).await;
    appeler(&b, "apply_commands", json!({"commandes": [{"op": "ajouter_noeud", "kind": "texture.couleur"}]})).await;
    let enregistre = json_de(&appeler(&b, "save_project", json!({"chemin": fichier.to_string_lossy()})).await);
    assert_eq!(enregistre["enregistre"], true, "{enregistre}");
    assert!(fichier.exists());
    // Sans chemin : le fichier du projet courant.
    assert!(!est_erreur(&appeler(&b, "save_project", json!({})).await));

    // Ouvrir un fichier absent est une erreur ; ouvrir le fichier écrit redonne son graphe.
    let absent = dossier.join("absent.projekt");
    assert!(est_erreur(&appeler(&b, "open_project", json!({"chemin": absent.to_string_lossy()})).await));
    appeler(&b, "undo", json!({"force": true})).await;
    assert_eq!(nb_noeuds(&graphe(&b).await), 0);
    let ouvert = appeler(&b, "open_project", json!({"chemin": fichier.to_string_lossy()})).await;
    assert!(!est_erreur(&ouvert), "{ouvert:?}");
    assert_eq!(nb_noeuds(&graphe(&b).await), 1);
    let _ = std::fs::remove_dir_all(dossier);
}

/// Identifiants créés par un lot (dans l'ordre des commandes `ajouter_noeud` ou `grouper`).
fn ids_du_lot(j: &Value) -> Vec<u64> {
    j["ids_crees"].as_array().unwrap().iter().map(|c| c["id"].as_u64().unwrap()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn describe_node_decrit_parametres_ports_et_modulation() {
    let b = banc(false).await;
    let j = json_de(
        &appeler(
            &b,
            "apply_commands",
            json!({"commandes": [
                {"op": "ajouter_noeud", "kind": "valeur.lfo", "ref": "l"},
                {"op": "ajouter_noeud", "kind": "geometrie.transformation", "ref": "t"},
                {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c"},
                {"op": "ajouter_noeud", "kind": "sortie.ecran", "ref": "s"},
                {"op": "relier", "de": {"noeud": "c", "port": "sortie"}, "vers": {"noeud": "s", "port": "entree"}},
                {"op": "lier_modulation", "noeud": "t", "param": "position_x", "source": "l", "canal": "valeur", "echelle": 2.0}
            ]}),
        )
        .await,
    );
    let ids = ids_du_lot(&j);
    let (l, t, c, s) = (ids[0], ids[1], ids[2], ids[3]);

    let d = json_de(&appeler(&b, "describe_node", json!({"noeud": t})).await);
    assert_eq!(d["kind"], "geometrie.transformation");
    assert_eq!(d["libelle_type"], "Transformation 3D");
    let px = d["parametres"].as_array().unwrap().iter().find(|p| p["id"] == "position_x").expect("position_x");
    assert_eq!(px["min"], -1000.0);
    assert_eq!(px["max"], 1000.0);
    assert_eq!(px["valeur"], 0.0);
    assert_eq!(px["modulation"]["source"], l);
    assert_eq!(px["modulation"]["canal"], "valeur");
    assert_eq!(px["modulation"]["echelle"], 2.0);
    let entree = d["entrees"].as_array().unwrap().iter().find(|p| p["nom"] == "entree").expect("entrée");
    assert!(entree["relie"].is_null(), "entrée non reliée : {entree}");

    let dc = json_de(&appeler(&b, "describe_node", json!({"noeud": c})).await);
    let sortie = dc["sorties"].as_array().unwrap().iter().find(|p| p["nom"] == "sortie").expect("sortie");
    assert_eq!(sortie["relie_a"], json!([format!("{s}.entree")]));
    assert!(dc["erreur"].is_null(), "{dc}");

    let ds = json_de(&appeler(&b, "describe_node", json!({"noeud": s})).await);
    let entree_s = ds["entrees"].as_array().unwrap().iter().find(|p| p["nom"] == "entree").expect("entrée");
    assert_eq!(entree_s["relie"], format!("{c}.sortie"));

    // Un nœud Canaux donne ses canaux, ou la raison pour laquelle il ne peut pas les lire.
    let dl = json_de(&appeler(&b, "describe_node", json!({"noeud": l})).await);
    assert!(dl.get("canaux").is_some() || dl.get("canaux_erreur").is_some(), "{dl}");
    assert!(est_erreur(&appeler(&b, "describe_node", json!({"noeud": 999999})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn set_params_regle_plusieurs_parametres_en_un_seul_undo() {
    let b = banc(false).await;
    let j = json_de(
        &appeler(
            &b,
            "apply_commands",
            json!({"commandes": [
                {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c"},
                {"op": "ajouter_noeud", "kind": "geometrie.transformation", "ref": "t"}
            ]}),
        )
        .await,
    );
    let ids = ids_du_lot(&j);
    let (c, t) = (ids[0], ids[1]);
    let r = json_de(
        &appeler(
            &b,
            "set_params",
            json!({"reglages": [
                {"noeud": c, "param": "couleur", "valeur": [0.0, 1.0, 0.0, 1.0]},
                {"noeud": t, "param": "position_x", "valeur": 3.5}
            ]}),
        )
        .await,
    );
    assert_eq!(r["applique"], true, "{r}");
    let g = graphe(&b).await;
    assert_eq!(g["nodes"][c.to_string()]["params"]["couleur"], json!({"Couleur": [0.0, 1.0, 0.0, 1.0]}));
    assert_eq!(g["nodes"][t.to_string()]["params"]["position_x"], json!({"Float": 3.5}));

    // Un seul undo défait les deux réglages (les deux nœuds restent).
    assert_eq!(json_de(&appeler(&b, "undo", json!({})).await)["effectue"], true);
    let g = graphe(&b).await;
    // Les nœuds créés portent leurs valeurs par défaut : l'annulation y revient.
    let couleur = &g["nodes"][c.to_string()]["params"]["couleur"];
    assert!(couleur.is_null() || *couleur == json!({"Couleur": [0.0, 0.0, 0.0, 1.0]}), "{g}");
    let px = &g["nodes"][t.to_string()]["params"]["position_x"];
    assert!(px.is_null() || *px == json!({"Float": 0.0}), "{g}");
    assert_eq!(nb_noeuds(&g), 2);

    // Une valeur de mauvais genre refuse tout le lot.
    let refus = appeler(
        &b,
        "set_params",
        json!({"reglages": [
            {"noeud": c, "param": "couleur", "valeur": [1.0, 1.0, 1.0, 1.0]},
            {"noeud": t, "param": "position_x", "valeur": "texte"}
        ]}),
    )
    .await;
    assert!(est_erreur(&refus));
    let couleur = graphe(&b).await["nodes"][c.to_string()]["params"]["couleur"].clone();
    assert_ne!(couleur, json!({"Couleur": [1.0, 1.0, 1.0, 1.0]}), "rien n'est appliqué");
    assert!(est_erreur(&appeler(&b, "set_params", json!({"reglages": []})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn connect_et_disconnect_avec_raccourcis_lisibles() {
    let b = banc(false).await;
    let j = json_de(
        &appeler(
            &b,
            "apply_commands",
            json!({"commandes": [
                {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c"},
                {"op": "ajouter_noeud", "kind": "sortie.ecran", "ref": "s"}
            ]}),
        )
        .await,
    );
    let ids = ids_du_lot(&j);
    let (c, s) = (ids[0], ids[1]);
    let de = format!("{c}.sortie");
    let vers = format!("{s}.entree");
    let r = json_de(&appeler(&b, "connect", json!({"de": de, "vers": vers})).await);
    assert_eq!(r["applique"], true, "{r}");
    assert_eq!(graphe(&b).await["links"].as_array().unwrap().len(), 1);
    // Écritures refusées : sans port, ou avec un nœud non numérique.
    assert!(est_erreur(&appeler(&b, "connect", json!({"de": format!("{c}"), "vers": vers})).await));
    assert!(est_erreur(&appeler(&b, "connect", json!({"de": "c.sortie", "vers": vers})).await));
    let r = json_de(&appeler(&b, "disconnect", json!({"de": de, "vers": vers})).await);
    assert_eq!(r["applique"], true, "{r}");
    assert_eq!(graphe(&b).await["links"].as_array().unwrap().len(), 0);
    // Annulable d'un undo : le lien revient.
    appeler(&b, "undo", json!({})).await;
    assert_eq!(graphe(&b).await["links"].as_array().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn group_nodes_ungroup_et_expose_param() {
    let b = banc(false).await;
    let j = json_de(
        &appeler(&b, "apply_commands", json!({"commandes": [{"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c"}]})).await,
    );
    let c = ids_du_lot(&j)[0];

    let g1 = json_de(&appeler(&b, "group_nodes", json!({"noeuds": [c], "nom": "Fond"})).await);
    assert_eq!(g1["applique"], true, "{g1}");
    let comp = g1["composant"].as_u64().expect("identifiant du composant");
    let g = graphe(&b).await;
    assert_eq!(g["nodes"][comp.to_string()]["kind"], "composant");
    assert_eq!(g["nodes"][c.to_string()]["parent"], comp);

    let e = json_de(&appeler(&b, "expose_param", json!({"composant": comp, "noeud": c, "param": "couleur", "nom": "Teinte"})).await);
    assert_eq!(e["applique"], true, "{e}");
    let g = graphe(&b).await;
    assert_eq!(g["nodes"][comp.to_string()]["exposes"]["Teinte"]["node"], c);
    assert_eq!(g["nodes"][comp.to_string()]["exposes"]["Teinte"]["param"], "couleur");

    let u = json_de(&appeler(&b, "ungroup", json!({"composant": comp})).await);
    assert_eq!(u["applique"], true, "{u}");
    let g = graphe(&b).await;
    assert!(g["nodes"].get(comp.to_string()).is_none(), "le composant a disparu");
    assert!(g["nodes"][c.to_string()]["parent"].is_null());
    assert_eq!(nb_noeuds(&g), 1);

    // Dégrouper s'annule : le composant revient.
    appeler(&b, "undo", json!({})).await;
    assert_eq!(nb_noeuds(&graphe(&b).await), 2);
    // Un composant inconnu est refusé.
    assert!(est_erreur(&appeler(&b, "ungroup", json!({"composant": 999999})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn list_examples_et_open_example_lisent_le_dossier_des_exemples() {
    let dossier = std::env::temp_dir().join(format!("projekt-mcp-exemples-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dossier);
    std::fs::create_dir_all(dossier.join("sous")).unwrap();
    std::fs::write(dossier.join("a.projekt"), Graph::new().to_json()).unwrap();
    std::fs::write(dossier.join("sous").join("b.projekt"), Graph::new().to_json()).unwrap();
    std::fs::write(dossier.join("notes.txt"), "pas un projet").unwrap();
    let racine = dossier.clone();
    let b = banc_hote(false, move |h| h.exemples = Some(racine)).await;

    let l = json_de(&appeler(&b, "list_examples", json!({})).await);
    let noms: Vec<&str> = l["exemples"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(noms, vec!["a.projekt", "sous/b.projekt"], "{l}");

    let ouvert = json_de(&appeler(&b, "open_example", json!({"nom": "sous/b.projekt"})).await);
    assert_eq!(ouvert["ouvert"], true, "{ouvert}");
    assert_eq!(ouvert["exemple"], "sous/b.projekt");
    // Hors du dossier, absent, ou pas un chemin relatif : refusé sans rien ouvrir.
    for nom in ["../a.projekt", "absent.projekt", "/etc/passwd"] {
        assert!(est_erreur(&appeler(&b, "open_example", json!({"nom": nom})).await), "{nom} doit être refusé");
    }
    let _ = std::fs::remove_dir_all(dossier);
}

#[tokio::test(flavor = "multi_thread")]
async fn list_examples_sans_dossier_est_une_erreur() {
    let b = banc(false).await;
    assert!(est_erreur(&appeler(&b, "list_examples", json!({})).await));
    assert!(est_erreur(&appeler(&b, "open_example", json!({"nom": "a.projekt"})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn snapshot_at_rend_a_un_instant_sans_changer_le_graphe() {
    let b = banc(false).await;
    let j = json_de(
        &appeler(
            &b,
            "apply_commands",
            json!({"commandes": [
                {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c", "params": {"couleur": [1.0, 0.0, 0.0, 1.0]}},
                {"op": "ajouter_noeud", "kind": "sortie.ecran", "ref": "s"},
                {"op": "relier", "de": {"noeud": "c", "port": "sortie"}, "vers": {"noeud": "s", "port": "entree"}}
            ]}),
        )
        .await,
    );
    let c = ids_du_lot(&j)[0];
    // `temps` et `position` ensemble, ou un temps négatif : refusés.
    assert!(est_erreur(&appeler(&b, "snapshot_at", json!({"temps": 1.0, "position": 4.0})).await));
    assert!(est_erreur(&appeler(&b, "snapshot_at", json!({"temps": -1.0})).await));
    let avant = graphe(&b).await;
    if !b.gpu {
        assert!(est_erreur(&appeler(&b, "snapshot_at", json!({})).await));
        return;
    }
    for (args, borne) in [
        (json!({}), 64),
        (json!({"temps": 2.5, "taille_max": 16}), 16),
        (json!({"position": 8.0, "noeud": c, "taille_max": 16}), 16),
    ] {
        let r = appeler(&b, "snapshot_at", args.clone()).await;
        assert!(!est_erreur(&r), "{args} : {r:?}");
        let ContentBlock::Image(img) = &r.content[0] else { panic!("image attendue : {:?}", r.content[0]) };
        use base64::Engine as _;
        let octets = base64::engine::general_purpose::STANDARD.decode(&img.data).unwrap();
        let png = image::load_from_memory(&octets).unwrap().to_rgba8();
        assert!(png.width().max(png.height()) <= borne, "{args}");
        assert_eq!(png.get_pixel(0, 0).0, [255, 0, 0, 255]);
    }
    assert_eq!(graphe(&b).await, avant, "le rendu à part ne change pas le graphe");
}

#[tokio::test(flavor = "multi_thread")]
async fn transport_commande_le_lecteur_audio() {
    let b = banc(false).await;
    // Sans Lecteur audio dans le projet : erreur claire.
    assert!(est_erreur(&appeler(&b, "transport", json!({"action": "pause"})).await));
    let j = json_de(
        &appeler(
            &b,
            "apply_commands",
            json!({"commandes": [
                {"op": "ajouter_noeud", "kind": "audio.lecteur", "ref": "l"},
                {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c"}
            ]}),
        )
        .await,
    );
    let ids = ids_du_lot(&j);
    let (l, c) = (ids[0], ids[1]);
    // Sans `noeud`, c'est le premier Lecteur audio du projet.
    let r = json_de(&appeler(&b, "transport", json!({"action": "pause"})).await);
    assert_eq!(r["noeud"], l, "{r}");
    assert_eq!(r["action"], "pause");
    let r = json_de(&appeler(&b, "transport", json!({"action": "aller_a", "position": 2.5, "noeud": l})).await);
    assert_eq!(r["action"], "aller_a");
    assert_eq!(r["position"], 2.5);
    assert_eq!(json_de(&appeler(&b, "transport", json!({"action": "lecture", "noeud": l})).await)["action"], "lecture");
    // Refusé : aller_a sans position, action inconnue, position négative, nœud qui n'est pas un lecteur.
    assert!(est_erreur(&appeler(&b, "transport", json!({"action": "aller_a"})).await));
    assert!(est_erreur(&appeler(&b, "transport", json!({"action": "avance"})).await));
    assert!(est_erreur(&appeler(&b, "transport", json!({"action": "aller_a", "position": -1.0})).await));
    assert!(est_erreur(&appeler(&b, "transport", json!({"action": "pause", "noeud": c})).await));
}

#[tokio::test(flavor = "multi_thread")]
async fn create_scene_3d_cree_la_scene_en_un_lot_annulable() {
    let b = banc(false).await;
    let r = json_de(
        &appeler(
            &b,
            "create_scene_3d",
            json!({
                "objets": [
                    {"forme": "sphere", "couleur": [1.0, 0.5, 0.2], "emission": 2.0},
                    {"forme": "cube", "position": [2.5, 0.0, 0.0], "rugosite": 0.8}
                ],
                "camera": {"azimut": 40.0, "distance": 6.0}
            }),
        )
        .await,
    );
    assert_eq!(r["applique"], true, "{r}");
    let (rendu, camera, lumiere) = (r["rendu"].as_u64().unwrap(), r["camera"].as_u64().unwrap(), r["lumiere"].as_u64().unwrap());
    assert!(r["sortie"].is_u64());
    let objets = r["objets"].as_array().unwrap();
    assert_eq!(objets.len(), 2);
    for o in objets {
        assert!(o["forme"].is_u64() && o["transformation"].is_u64() && o["materiau"].is_u64(), "{o}");
    }
    // Rendu, sortie, caméra, lumière, puis trois nœuds par objet.
    assert_eq!(nb_noeuds(&graphe(&b).await), 4 + 6);

    let d = json_de(&appeler(&b, "describe_node", json!({"noeud": rendu})).await);
    let entree = |nom: &str| d["entrees"].as_array().unwrap().iter().find(|p| p["nom"] == nom).cloned().unwrap();
    assert_eq!(entree("objet1")["relie"], format!("{}.sortie", objets[0]["materiau"]));
    assert_eq!(entree("objet2")["relie"], format!("{}.sortie", objets[1]["materiau"]));
    assert_eq!(entree("camera")["relie"], format!("{camera}.sortie"));
    assert_eq!(entree("lumiere1")["relie"], format!("{lumiere}.sortie"));

    let m = json_de(&appeler(&b, "describe_node", json!({"noeud": objets[0]["materiau"]})).await);
    let p = |id: &str| m["parametres"].as_array().unwrap().iter().find(|x| x["id"] == id).cloned().unwrap();
    assert_eq!(p("emission_intensite")["valeur"], 2.0);
    // Valeurs f32 : comparaison à une tolérance près.
    let couleur: Vec<f64> = p("couleur")["valeur"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
    assert_eq!(couleur.len(), 4);
    for (obtenu, attendu) in couleur.iter().zip([1.0, 0.5, 0.2, 1.0]) {
        assert!((obtenu - attendu).abs() < 1e-6, "{couleur:?}");
    }

    // Un seul undo retire toute la scène.
    appeler(&b, "undo", json!({})).await;
    assert_eq!(nb_noeuds(&graphe(&b).await), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn create_scene_3d_refuse_les_objets_invalides_sans_rien_creer() {
    let b = banc(false).await;
    assert!(est_erreur(&appeler(&b, "create_scene_3d", json!({"objets": [{"forme": "pyramide"}]})).await));
    let trop: Vec<Value> = (0..17).map(|_| json!({"forme": "cube"})).collect();
    assert!(est_erreur(&appeler(&b, "create_scene_3d", json!({"objets": trop})).await));
    assert!(est_erreur(&appeler(&b, "create_scene_3d", json!({"objets": [{"forme": "sphere", "couleur": [1.0]}]})).await));
    assert_eq!(nb_noeuds(&graphe(&b).await), 0);
    // Sans lumière : pas de nœud lumière, et le Rendu 3D n'en reçoit pas.
    let r = json_de(&appeler(&b, "create_scene_3d", json!({"objets": [], "lumiere": false})).await);
    assert!(r["lumiere"].is_null(), "{r}");
    assert_eq!(nb_noeuds(&graphe(&b).await), 3, "rendu, sortie, caméra");
}

#[tokio::test(flavor = "multi_thread")]
async fn set_preview_mode_regle_chaque_mode_et_la_pause() {
    let b = banc(false).await;
    let r = json_de(&appeler(&b, "set_preview_mode", json!({})).await);
    assert_eq!(r["mode"], "survol");
    assert_eq!(r["modes"], json!(["tous", "sortie", "survol", "fige"]));
    assert_eq!(r["pause"], false);

    for mode in ["tous", "sortie", "survol", "fige"] {
        let r = json_de(&appeler(&b, "set_preview_mode", json!({"mode": mode})).await);
        assert_eq!(r["mode"], mode);
        assert_eq!(r["pause"], false, "régler le mode ne touche pas à la pause");
    }

    let r = json_de(&appeler(&b, "set_preview_mode", json!({"pause": true})).await);
    assert_eq!(r["pause"], true);
    assert_eq!(r["mode"], "fige", "la pause seule laisse le mode inchangé");

    let r = json_de(&appeler(&b, "set_preview_mode", json!({"mode": "sortie"})).await);
    assert_eq!(r["mode"], "sortie");
    assert_eq!(r["pause"], true, "le mode seul laisse la pause inchangée");

    let r = json_de(&appeler(&b, "set_preview_mode", json!({"pause": false})).await);
    assert_eq!(r["pause"], false);

    // Un mode inconnu est refusé, avec les valeurs acceptées, et rien ne change.
    let e = appeler(&b, "set_preview_mode", json!({"mode": "inconnu"})).await;
    assert!(est_erreur(&e));
    let ContentBlock::Text(t) = &e.content[0] else { panic!("texte attendu") };
    assert!(t.text.contains("inconnu") && t.text.contains("survol"), "message : {}", t.text);
    let r = json_de(&appeler(&b, "set_preview_mode", json!({})).await);
    assert_eq!(r["mode"], "sortie");
    assert_eq!(r["pause"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn arrange_nodes_range_sans_chevauchement_et_s_annule_en_un_pas() {
    let b = banc(false).await;
    // Trois nœuds au même endroit (position par défaut) : le rangement doit les séparer.
    appeler(
        &b,
        "apply_commands",
        json!({"commandes": [
            {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c"},
            {"op": "ajouter_noeud", "kind": "texture.couleur", "ref": "d"},
            {"op": "ajouter_noeud", "kind": "sortie.ecran", "ref": "s"},
            {"op": "relier", "de": {"noeud": "c", "port": "sortie"}, "vers": {"noeud": "s", "port": "entree"}}
        ]}),
    )
    .await;
    let avant = graphe(&b).await;
    let positions = |g: &Value| -> Vec<Value> { g["nodes"].as_object().unwrap().values().map(|n| n["position"].clone()).collect() };

    let r = json_de(&appeler(&b, "arrange_nodes", json!({})).await);
    assert_eq!(r["applique"], true);

    let apres = graphe(&b).await;
    assert_ne!(positions(&apres), positions(&avant), "le rangement doit déplacer des nœuds");
    let g = projekt_graph::Graph::from_json(&apres.to_string()).expect("graphe relisible");

    // Aucune boîte de nœud ne chevauche une autre.
    let boites: Vec<([f32; 2], [f32; 2])> = g
        .nodes()
        .map(|n| {
            let t = projekt_graph::rangement::taille_estimee(&g, n.id);
            (n.position, [n.position[0] + t[0], n.position[1] + t[1]])
        })
        .collect();
    for (i, a) in boites.iter().enumerate() {
        for autre in &boites[i + 1..] {
            let chevauche = a.0[0] < autre.1[0] && autre.0[0] < a.1[0] && a.0[1] < autre.1[1] && autre.0[1] < a.1[1];
            assert!(!chevauche, "nœuds qui se chevauchent : {a:?} et {autre:?}");
        }
    }

    // Le flux va de gauche à droite : la sortie est à droite de toutes les sources.
    let x_sortie = g.nodes().find(|n| n.kind == "sortie.ecran").unwrap().position[0];
    for n in g.nodes().filter(|n| n.kind == "texture.couleur") {
        assert!(n.position[0] < x_sortie, "source {:?} à droite de la sortie", n.position);
    }

    // Un seul undo annule tout le rangement : les positions reviennent, les nœuds restent.
    let u = json_de(&appeler(&b, "undo", json!({})).await);
    assert_eq!(u["effectue"], true);
    let annule = graphe(&b).await;
    assert_eq!(positions(&annule), positions(&avant));
    assert_eq!(nb_noeuds(&annule), 3);

    // Le second undo annule le lot de création : le rangement n'avait compté que pour un pas.
    appeler(&b, "undo", json!({})).await;
    assert_eq!(nb_noeuds(&graphe(&b).await), 0);
}
