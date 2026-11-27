//! Tests d'intégration : un vrai client rmcp (HTTP streamable) appelle chaque outil d'un
//! serveur branché sur un hôte en mémoire (graphe et History réels, rendu headless si GPU).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use projekt_engine::Engine;
use projekt_graph::{Graph, History, NodeId, registry};
use projekt_mcp::{
    CommandeMcp, EtatGraphe, ErreurCommande, ErreurNoeud, Hote, RapportErreurs, ResultatHistorique, ResultatLot,
    ServeurMcp, appliquer_commandes, demarrer, png_borne,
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
}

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
        Self { history: History::new(Graph::new()), engine, info_gpu }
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

    fn annuler(&mut self) -> Result<ResultatHistorique, String> {
        let fait = self.history.undo().map_err(|e| e.to_string())?.is_some();
        Ok(self.etat_historique(fait))
    }

    fn refaire(&mut self) -> Result<ResultatHistorique, String> {
        let fait = self.history.redo().map_err(|e| e.to_string())?.is_some();
        Ok(self.etat_historique(fait))
    }

    fn ableton(&mut self) -> Option<Value> {
        Some(json!({ "tempo": 120.0 }))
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
    fn annuler(&mut self) -> Result<ResultatHistorique, String> {
        self.0.annuler()
    }
    fn refaire(&mut self) -> Result<ResultatHistorique, String> {
        self.0.refaire()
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
    let (serveur, pont) = demarrer(0).expect("serveur MCP");
    let arret = Arc::new(AtomicBool::new(false));
    let (tx_gpu, rx_gpu) = std::sync::mpsc::channel();
    let a = arret.clone();
    let thread = std::thread::spawn(move || {
        let hote = HoteMemoire::nouveau();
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
        "describe_capabilities", "get_graph", "apply_commands", "create_shader", "get_errors", "snapshot", "undo",
        "redo", "get_ableton",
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
