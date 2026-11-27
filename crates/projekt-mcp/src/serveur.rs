//! Démarrage du serveur HTTP streamable sur 127.0.0.1.

use std::net::{SocketAddr, TcpListener};
use std::thread::JoinHandle;

use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use tokio_util::sync::CancellationToken;

use crate::outils::Outils;
use crate::{Pont, canal};

/// En-têtes `Host` acceptés : le serveur n'écoute que sur la boucle locale (défense contre le
/// DNS rebinding). Le port n'est pas contrôlé, car il dépend de `PROJEKT_MCP_PORT`.
pub const HOTES_AUTORISES: [&str; 3] = ["localhost", "127.0.0.1", "::1"];
/// En-tête `Origin` accepté quand un client navigateur en envoie un : pages locales seulement.
/// Un client sans navigateur (Claude Code, etc.) n'envoie pas d'`Origin` et passe.
pub const ORIGINES_AUTORISEES: [&str; 3] = ["http://localhost:*", "http://127.0.0.1:*", "http://[::1]:*"];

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

/// Réveil de l'application : appelé par le serveur à chaque requête reçue, après l'avoir mise
/// dans le [`Pont`]. Il doit réveiller la boucle de l'interface (par exemple
/// `egui::Context::request_repaint`), qui ne tourne pas forcément : fenêtre réduite ou cachée.
pub type Reveil = std::sync::Arc<dyn Fn() + Send + Sync>;

/// Démarre le serveur sur `127.0.0.1:port` (0 : port libre au choix). Renvoie le serveur et
/// le [`Pont`] que l'application doit traiter.
pub fn demarrer(port: u16) -> std::io::Result<(ServeurMcp, Pont)> {
    demarrer_avec_reveil(port, std::sync::Arc::new(|| {}))
}

/// Comme [`demarrer`], avec le réveil `reveil` appelé à chaque requête.
pub fn demarrer_avec_reveil(port: u16, reveil: Reveil) -> std::io::Result<(ServeurMcp, Pont)> {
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
            let outils = Outils::new(tx, reveil);
            let service = StreamableHttpService::new(
                move || Ok(outils.clone()),
                std::sync::Arc::new(LocalSessionManager::default()),
                StreamableHttpServerConfig::default()
                    .with_allowed_hosts(HOTES_AUTORISES)
                    .with_allowed_origins(ORIGINES_AUTORISEES)
                    .with_cancellation_token(jeton.child_token()),
            );
            let routeur = axum::Router::new().nest_service("/mcp", service);
            let _ = axum::serve(ecoute, routeur).with_graceful_shutdown(async move { jeton.cancelled_owned().await }).await;
        });
    })?;
    Ok((ServeurMcp { adresse, arret, thread: Some(thread) }, pont))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;

    /// Envoie une requête HTTP brute et renvoie la ligne de statut de la réponse.
    fn statut(port: u16, entetes: &str) -> String {
        let mut flux = TcpStream::connect(("127.0.0.1", port)).unwrap();
        flux.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let requete = format!("GET /mcp HTTP/1.1\r\n{entetes}Connection: close\r\n\r\n");
        flux.write_all(requete.as_bytes()).unwrap();
        let mut reponse = String::new();
        let _ = flux.read_to_string(&mut reponse);
        reponse.lines().next().unwrap_or_default().to_string()
    }

    #[test]
    fn les_hotes_et_origines_etrangers_sont_refuses() {
        let (serveur, _pont) = demarrer(0).unwrap();
        let port = serveur.adresse().port();
        // DNS rebinding : un nom étranger, même pointant sur 127.0.0.1, est refusé.
        assert!(statut(port, "Host: evil.example\r\n").contains(" 403 "), "hôte étranger");
        assert!(statut(port, &format!("Host: evil.example:{port}\r\n")).contains(" 403 "));
        // Page web d'une autre origine : refusée aussi, hôte local ou non.
        assert!(statut(port, &format!("Host: 127.0.0.1:{port}\r\nOrigin: https://evil.example\r\n")).contains(" 403 "));
        // Hôte local sans Origin (client MCP) : pas refusé par ces contrôles.
        assert!(!statut(port, &format!("Host: 127.0.0.1:{port}\r\n")).contains(" 403 "), "hôte local accepté");
    }
}
