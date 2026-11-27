//! Serveur MCP intégré de l'application : un vrai client rmcp (HTTP streamable) appelle les
//! outils, et l'hôte réel de l'application (`HoteMcp`, sur ce thread, comme dans la boucle
//! d'images) répond sur un `History` réel. Sans GPU, définir PROJEKT_SANS_GPU=1 : le moteur
//! est alors absent et les outils de rendu répondent par une erreur claire.

use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use projekt_app::mcp::{self, HoteMcp};
use projekt_app::projet::Projet;
use projekt_engine::Engine;
use projekt_graph::Graph;
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, ClientConfig, ContentBlock};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde_json::{Value, json};

/// Appelle un outil et renvoie son JSON, ou l'erreur décrite par le serveur.
async fn appeler(
    client: &rmcp::service::RunningService<rmcp::RoleClient, ClientConfig>,
    outil: &str,
    args: Value,
) -> Result<Value, String> {
    let mut p = CallToolRequestParams::new(outil.to_string());
    if let Value::Object(m) = args {
        p = p.with_arguments(m);
    }
    let r = client.call_tool(p).await.map_err(|e| format!("{outil} : {e}"))?;
    let texte = match r.content.first() {
        Some(ContentBlock::Text(t)) => t.text.clone(),
        autre => return Err(format!("{outil} : texte attendu, reçu {autre:?}")),
    };
    let v: Value = serde_json::from_str(&texte).map_err(|e| format!("{outil} : JSON invalide ({e}) : {texte}"))?;
    if r.is_error == Some(true) {
        return Err(format!("{outil} : erreur renvoyée : {v}"));
    }
    Ok(v)
}

/// Scénario côté client : liste les outils, ajoute deux nœuds et les relie en un lot, les
/// annule, puis les rétablit. Renvoie les noms des outils et les réponses utiles.
async fn scenario(url: String) -> Result<(Vec<String>, Value), String> {
    let transport = StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig::with_uri(url));
    let client = ClientConfig::default().serve(transport).await.map_err(|e| format!("connexion : {e}"))?;

    let noms: Vec<String> = client
        .list_all_tools()
        .await
        .map_err(|e| format!("list_tools : {e}"))?
        .into_iter()
        .map(|t| t.name.to_string())
        .collect();

    let lot = json!({ "commandes": [
        { "op": "ajouter_noeud", "kind": "texture.couleur", "ref": "c", "params": { "couleur": [1, 0, 0.2, 1] } },
        { "op": "ajouter_noeud", "kind": "sortie.ecran", "ref": "s", "position": [240, 0] },
        { "op": "relier", "de": { "noeud": "c", "port": "sortie" }, "vers": { "noeud": "s", "port": "entree" } }
    ]});
    let applique = appeler(&client, "apply_commands", lot).await?;
    if applique["applique"] != json!(true) || applique["ids_crees"].as_array().map(Vec::len) != Some(2) {
        return Err(format!("apply_commands inattendu : {applique}"));
    }

    let annule = appeler(&client, "undo", json!({})).await?;
    if annule["effectue"] != json!(true) {
        return Err(format!("undo inattendu : {annule}"));
    }
    let graphe = appeler(&client, "get_graph", json!({})).await?;
    let nb = graphe["graphe"]["nodes"].as_object().map_or(0, |m| m.len());
    if nb != 0 {
        return Err(format!("après undo, {nb} nœud(s) restant(s)"));
    }
    let retabli = appeler(&client, "redo", json!({})).await?;
    if retabli["effectue"] != json!(true) {
        return Err(format!("redo inattendu : {retabli}"));
    }
    let ableton = appeler(&client, "get_ableton", json!({})).await?;

    client.cancel().await.ok();
    Ok((noms, ableton))
}

#[test]
fn le_serveur_expose_les_outils_et_passe_par_history() {
    let serveur = mcp::lancer(0).expect("serveur MCP de test");
    let url = serveur.serveur.url();

    let mut projet = Projet::depuis_graphe(Graph::new(), None);
    let mut principal = None;
    let mut moteur = match Engine::new_headless() {
        Ok(e) => Some(e),
        Err(e) if std::env::var("PROJEKT_SANS_GPU").is_ok_and(|v| v == "1") => {
            eprintln!("moteur absent (PROJEKT_SANS_GPU=1) : {e}");
            None
        }
        Err(e) => panic!("aucun adaptateur GPU ({e}) ; définir PROJEKT_SANS_GPU=1 pour sauter le rendu"),
    };

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
            .and_then(|rt| rt.block_on(scenario(url)));
        let _ = tx.send(r);
    });

    // Boucle d'images : le serveur est traité ici, sur le thread de la « fenêtre ».
    let resultat = loop {
        match rx.try_recv() {
            Ok(r) => break r,
            Err(TryRecvError::Disconnected) => panic!("le client de test s'est arrêté sans résultat"),
            Err(TryRecvError::Empty) => {}
        }
        let mut hote = HoteMcp {
            projet: &mut projet,
            principal: &mut principal,
            moteur: moteur.as_mut(),
            composant: None,
            temps: 0.0,
            projet_remplace: false,
            reglages: None,
        };
        serveur.pont.traiter_une(&mut hote, Duration::from_millis(10));
    };

    let (noms, ableton) = resultat.expect("scénario MCP");
    for attendu in ["apply_commands", "get_graph", "get_errors", "snapshot", "undo", "redo", "get_ableton"] {
        assert!(noms.iter().any(|n| n == attendu), "outil « {attendu} » absent : {noms:?}");
    }
    assert_eq!(ableton["disponible"], json!(false), "sans Link, get_ableton le dit");
    // Après le redo du scénario, les deux nœuds sont de nouveau dans le projet.
    assert_eq!(projet.history.graph().nodes().count(), 2);
    assert!(projet.history.can_undo());
}

#[test]
fn un_port_occupe_donne_un_message_sans_plantage() {
    let occupe = std::net::TcpListener::bind("127.0.0.1:0").expect("port libre");
    let port = occupe.local_addr().unwrap().port();
    let erreur = mcp::lancer(port).err().expect("le port est occupé");
    assert!(erreur.contains("occupé"), "{erreur}");
    assert!(erreur.contains(&port.to_string()), "{erreur}");
}
