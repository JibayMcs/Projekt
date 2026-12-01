//! Network access of the update: HTTP over rustls (ureq), without system OpenSSL. Every
//! function is blocking: it always runs in a background thread.

use std::io::Read;

use projekt_i18n::t;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::time::Duration;

/// Total timeout for fetching the manifest: short, the application must never wait.
pub const DELAY_MANIFEST: Duration = Duration::from_secs(6);
/// Connection and response timeout for downloading an archive.
const DELAY_CONNECT: Duration = Duration::from_secs(15);
/// Overall timeout for downloading an archive: a connection stuck mid-transfer must not
/// leave the installation waiting forever.
pub const DELAY_ARCHIVE: Duration = Duration::from_secs(600);

/// Step of an installation, read by the interface while the thread works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Preparation,
    Download,
    Check,
    Extraction,
    Replacement,
    Finished,
}

impl Step {
    pub fn label(self) -> &'static str {
        match self {
            Step::Preparation => crate::theme::label_of("update.step.preparation"),
            Step::Download => crate::theme::label_of("update.step.download"),
            Step::Check => crate::theme::label_of("update.step.check"),
            Step::Extraction => crate::theme::label_of("update.step.extraction"),
            Step::Replacement => crate::theme::label_of("update.step.replacement"),
            Step::Finished => crate::theme::label_of("update.step.finished"),
        }
    }

    fn from(n: u8) -> Self {
        [Step::Preparation, Step::Download, Step::Check, Step::Extraction, Step::Replacement, Step::Finished]
            .get(n as usize)
            .copied()
            .unwrap_or(Step::Finished)
    }
}

/// Progress shared between the installation thread and the interface.
#[derive(Default)]
pub struct Progress {
    received: AtomicU64,
    total: AtomicU64,
    step: AtomicU8,
}

impl Progress {
    pub fn step(&self) -> Step {
        Step::from(self.step.load(Ordering::Relaxed))
    }

    pub(super) fn advance_to(&self, e: Step) {
        self.step.store(e as u8, Ordering::Relaxed);
    }

    /// Downloaded fraction, between 0 and 1 (0 while the size is unknown).
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 { 0.0 } else { (self.received.load(Ordering::Relaxed) as f32 / total as f32).min(1.0) }
    }

    pub fn bytes_received(&self) -> u64 {
        self.received.load(Ordering::Relaxed)
    }
}

/// Only HTTPS is accepted, except towards the local machine (test server, PROJEKT_UPDATE_URL).
pub fn url_allowed(url: &str) -> Result<(), String> {
    if url.starts_with("https://") {
        return Ok(());
    }
    if let Some(remains) = url.strip_prefix("http://") {
        let host = remains.split(['/', '?', '#']).next().unwrap_or("");
        let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
        let name = if let Some(ipv6) = host.strip_prefix('[') { ipv6.split(']').next().unwrap_or("") } else { host.split(':').next().unwrap_or("") };
        if matches!(name, "localhost" | "127.0.0.1" | "::1") {
            return Ok(());
        }
    }
    Err(t!("update.error.https_required", url = url))
}

fn agent(global: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(global)
        .timeout_connect(Some(DELAY_CONNECT))
        .timeout_recv_response(Some(DELAY_CONNECT))
        .user_agent(format!("Projekt/{}", crate::version()))
        .build()
        .into()
}

/// Downloads a small text (the manifest) within the short timeout.
pub fn download_text(url: &str, max: u64) -> Result<String, String> {
    url_allowed(url)?;
    let mut response = agent(Some(DELAY_MANIFEST)).get(url).call().map_err(|e| format!("{url} : {e}"))?;
    response
        .body_mut()
        .with_config()
        .limit(max)
        .read_to_string()
        .map_err(|e| format!("{url} : {e}"))
}

/// Downloads an archive into memory, refusing to go beyond the announced `size` bytes.
/// The archive is written nowhere before it is verified.
pub fn download_bytes(url: &str, size: u64, progress: &Progress) -> Result<Vec<u8>, String> {
    url_allowed(url)?;
    progress.total.store(size, Ordering::Relaxed);
    progress.received.store(0, Ordering::Relaxed);
    let mut response = agent(Some(DELAY_ARCHIVE)).get(url).call().map_err(|e| format!("{url} : {e}"))?;
    let mut reader = response.body_mut().with_config().limit(size + 1).reader();
    let mut bytes = Vec::with_capacity(size.min(1 << 30) as usize);
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buffer).map_err(|e| t!("update.error.download_interrupted", error = e))?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..n]);
        progress.received.store(bytes.len() as u64, Ordering::Relaxed);
        if bytes.len() as u64 > size {
            return Err(t!("update.error.archive_too_big", size = size));
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_and_the_local_machine_are_accepted() {
        assert!(url_allowed("https://projekt.jibaymcs.fr/mises-a-jour/latest.json").is_ok());
        assert!(url_allowed("http://127.0.0.1:5000/latest.json").is_ok());
        assert!(url_allowed("http://localhost/x").is_ok());
        assert!(url_allowed("http://[::1]:80/x").is_ok());
        assert!(url_allowed("http://projekt.jibaymcs.fr/x").is_err());
        assert!(url_allowed("http://127.0.0.1@evil.example/x").is_err());
        assert!(url_allowed("ftp://x/y").is_err());
        assert!(url_allowed("file:///etc/passwd").is_err());
    }
}
