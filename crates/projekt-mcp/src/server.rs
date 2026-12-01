//! Startup of the streamable HTTP server on 127.0.0.1.

use std::net::{SocketAddr, TcpListener};
use std::thread::JoinHandle;

use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use tokio_util::sync::CancellationToken;

use crate::tools::Tools;
use crate::{Bridge, channel};

/// Accepted `Host` headers: the server only listens on the loopback interface (defense against
/// DNS rebinding). The port is not checked, because it depends on `PROJEKT_MCP_PORT`.
pub const ALLOWED_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "::1"];
/// Accepted `Origin` header when a browser client sends one: local pages only. A client that is
/// not a browser (Claude Code, etc.) sends no `Origin` and passes.
pub const ALLOWED_ORIGINS: [&str; 3] = ["http://localhost:*", "http://127.0.0.1:*", "http://[::1]:*"];

/// Default port of the server.
pub const DEFAULT_PORT: u16 = 47811;
/// Environment variable that overrides the port.
pub const PORT_VAR: &str = "PROJEKT_MCP_PORT";

/// Port requested by a value of [`PORT_VAR`] (the default if absent or invalid).
pub fn port_from(value: Option<&str>) -> u16 {
    value.and_then(|v| v.trim().parse::<u16>().ok()).unwrap_or(DEFAULT_PORT)
}

/// Port configured by the environment.
pub fn default_port() -> u16 {
    port_from(std::env::var(PORT_VAR).ok().as_deref())
}

/// Running server (in its own thread); it stops when dropped.
pub struct McpServer {
    address: SocketAddr,
    stop: CancellationToken,
    thread: Option<JoinHandle<()>>,
}

impl McpServer {
    pub fn address(&self) -> SocketAddr {
        self.address
    }
    /// URL of the MCP entry point (to put in `.mcp.json`).
    pub fn url(&self) -> String {
        format!("http://{}/mcp", self.address)
    }
}

impl Drop for McpServer {
    fn drop(&mut self) {
        self.stop.cancel();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Wakeup of the application: called by the server on each received request, after putting it
/// in the [`Bridge`]. It must wake the interface loop (for example
/// `egui::Context::request_repaint`), which is not necessarily running: window minimized or hidden.
pub type Wakeup = std::sync::Arc<dyn Fn() + Send + Sync>;

/// Starts the server on `127.0.0.1:port` (0: any free port). Returns the server and the
/// [`Bridge`] that the application must process.
pub fn start(port: u16) -> std::io::Result<(McpServer, Bridge)> {
    start_with_wakeup(port, std::sync::Arc::new(|| {}))
}

/// Like [`start`], with the `wakeup` called on each request.
pub fn start_with_wakeup(port: u16, wakeup: Wakeup) -> std::io::Result<(McpServer, Bridge)> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    listener.set_nonblocking(true)?;
    let address = listener.local_addr()?;
    let (tx, bridge) = channel();
    let stop = CancellationToken::new();
    let token = stop.clone();
    let thread = std::thread::Builder::new().name("projekt-mcp".into()).spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("projekt-mcp: runtime failed: {e}");
                return;
            }
        };
        rt.block_on(async move {
            let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { return };
            let tools = Tools::new(tx, wakeup);
            let service = StreamableHttpService::new(
                move || Ok(tools.clone()),
                std::sync::Arc::new(LocalSessionManager::default()),
                StreamableHttpServerConfig::default()
                    .with_allowed_hosts(ALLOWED_HOSTS)
                    .with_allowed_origins(ALLOWED_ORIGINS)
                    .with_cancellation_token(token.child_token()),
            );
            let router = axum::Router::new().nest_service("/mcp", service);
            let _ = axum::serve(listener, router).with_graceful_shutdown(async move { token.cancelled_owned().await }).await;
        });
    })?;
    Ok((McpServer { address, stop, thread: Some(thread) }, bridge))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;

    /// Sends a raw HTTP request and returns the status line of the response.
    fn status(port: u16, entetes: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let request = format!("GET /mcp HTTP/1.1\r\n{entetes}Connection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).unwrap();
        let mut response = String::new();
        let _ = stream.read_to_string(&mut response);
        response.lines().next().unwrap_or_default().to_string()
    }

    #[test]
    fn foreign_hosts_and_origins_are_refused() {
        let (server, _bridge) = start(0).unwrap();
        let port = server.address().port();
        // DNS rebinding: a foreign name, even pointing to 127.0.0.1, is refused.
        assert!(status(port, "Host: evil.example\r\n").contains(" 403 "), "foreign host");
        assert!(status(port, &format!("Host: evil.example:{port}\r\n")).contains(" 403 "));
        // Web page from another origin: refused too, local host or not.
        assert!(status(port, &format!("Host: 127.0.0.1:{port}\r\nOrigin: https://evil.example\r\n")).contains(" 403 "));
        // Local host without Origin (MCP client): not refused by these checks.
        assert!(!status(port, &format!("Host: 127.0.0.1:{port}\r\n")).contains(" 403 "), "local host accepted");
    }
}
