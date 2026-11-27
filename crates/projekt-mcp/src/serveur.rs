//! Démarrage du serveur HTTP streamable sur 127.0.0.1.

use std::net::{SocketAddr, TcpListener};
use std::thread::JoinHandle;

use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use tokio_util::sync::CancellationToken;

use crate::outils::Outils;
use crate::{Pont, canal};

/// Port par défaut du serveur.
pub const PORT_DEFAUT: u16 = 47811;
/// Variable d'environnement qui surcharge le port.
pub const VARIABLE_PORT: &str = "PROJEKT_MCP_PORT";

/// Port demandé par une valeur de [`VARIABLE_PORT`] (le défaut si absente ou invalide).
pub fn port_depuis(valeur: Option<&str>) -> u16 {
    valeur.and_then(|v| v.trim().parse::<u16>().ok()).unwrap_or(PORT_DEFAUT)
}

/// Port configuré par l'environnement.
pub fn port_par_defaut() -> u16 {
    port_depuis(std::env::var(VARIABLE_PORT).ok().as_deref())
}

/// Serveur en marche (dans son propre thread) ; il s'arrête quand on le lâche.
pub struct ServeurMcp {
    adresse: SocketAddr,
    arret: CancellationToken,
    thread: Option<JoinHandle<()>>,
}

impl ServeurMcp {
    pub fn adresse(&self) -> SocketAddr {
        self.adresse
    }
    /// URL du point d'entrée MCP (à mettre dans `.mcp.json`).
    pub fn url(&self) -> String {
        format!("http://{}/mcp", self.adresse)
    }
}

impl Drop for ServeurMcp {
    fn drop(&mut self) {
        self.arret.cancel();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Démarre le serveur sur `127.0.0.1:port` (0 : port libre au choix). Renvoie le serveur et
/// le [`Pont`] que l'application doit traiter.
pub fn demarrer(port: u16) -> std::io::Result<(ServeurMcp, Pont)> {
    let ecoute = TcpListener::bind(("127.0.0.1", port))?;
    ecoute.set_nonblocking(true)?;
    let adresse = ecoute.local_addr()?;
    let (tx, pont) = canal();
    let arret = CancellationToken::new();
    let jeton = arret.clone();
    let thread = std::thread::Builder::new().name("projekt-mcp".into()).spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("projekt-mcp : runtime impossible : {e}");
                return;
            }
        };
        rt.block_on(async move {
            let Ok(ecoute) = tokio::net::TcpListener::from_std(ecoute) else { return };
            let outils = Outils::new(tx);
            let service = StreamableHttpService::new(
                move || Ok(outils.clone()),
                std::sync::Arc::new(LocalSessionManager::default()),
                StreamableHttpServerConfig::default().with_cancellation_token(jeton.child_token()),
            );
            let routeur = axum::Router::new().nest_service("/mcp", service);
            let _ = axum::serve(ecoute, routeur).with_graceful_shutdown(async move { jeton.cancelled_owned().await }).await;
        });
    })?;
    Ok((ServeurMcp { adresse, arret, thread: Some(thread) }, pont))
}
