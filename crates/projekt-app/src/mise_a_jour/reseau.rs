//! Accès réseau de la mise à jour : HTTP en rustls (ureq), sans OpenSSL système. Chaque
//! fonction est bloquante : elle tourne toujours dans un fil d'arrière-plan.

use std::io::Read;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::time::Duration;

/// Délai total de la récupération du manifeste : court, l'application ne doit jamais attendre.
pub const DELAI_MANIFESTE: Duration = Duration::from_secs(6);
/// Délai de connexion et de réponse du téléchargement d'une archive.
const DELAI_CONNEXION: Duration = Duration::from_secs(15);
/// Délai global du téléchargement d'une archive : une connexion bloquée en cours de transfert
/// ne doit pas laisser l'installation attendre indéfiniment.
pub const DELAI_ARCHIVE: Duration = Duration::from_secs(600);

/// Étape d'une installation, lue par l'interface pendant que le fil travaille.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etape {
    Preparation,
    Telechargement,
    Verification,
    Extraction,
    Remplacement,
    Termine,
}

impl Etape {
    pub fn libelle(self) -> &'static str {
        match self {
            Etape::Preparation => "Préparation",
            Etape::Telechargement => "Téléchargement",
            Etape::Verification => "Vérification de l'archive",
            Etape::Extraction => "Extraction",
            Etape::Remplacement => "Remplacement des fichiers",
            Etape::Termine => "Terminé",
        }
    }

    fn depuis(n: u8) -> Self {
        [Etape::Preparation, Etape::Telechargement, Etape::Verification, Etape::Extraction, Etape::Remplacement, Etape::Termine]
            .get(n as usize)
            .copied()
            .unwrap_or(Etape::Termine)
    }
}

/// Avancement partagé entre le fil d'installation et l'interface.
#[derive(Default)]
pub struct Progression {
    recu: AtomicU64,
    total: AtomicU64,
    etape: AtomicU8,
}

impl Progression {
    pub fn etape(&self) -> Etape {
        Etape::depuis(self.etape.load(Ordering::Relaxed))
    }

    pub(super) fn passer_a(&self, e: Etape) {
        self.etape.store(e as u8, Ordering::Relaxed);
    }

    /// Fraction téléchargée, entre 0 et 1 (0 tant que la taille est inconnue).
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 { 0.0 } else { (self.recu.load(Ordering::Relaxed) as f32 / total as f32).min(1.0) }
    }

    pub fn octets_recus(&self) -> u64 {
        self.recu.load(Ordering::Relaxed)
    }
}

/// Seul le HTTPS est accepté, sauf vers la machine locale (serveur de test, PROJEKT_MISE_A_JOUR_URL).
pub fn url_autorisee(url: &str) -> Result<(), String> {
    if url.starts_with("https://") {
        return Ok(());
    }
    if let Some(reste) = url.strip_prefix("http://") {
        let hote = reste.split(['/', '?', '#']).next().unwrap_or("");
        let hote = hote.rsplit_once('@').map_or(hote, |(_, h)| h);
        let nom = if let Some(ipv6) = hote.strip_prefix('[') { ipv6.split(']').next().unwrap_or("") } else { hote.split(':').next().unwrap_or("") };
        if matches!(nom, "localhost" | "127.0.0.1" | "::1") {
            return Ok(());
        }
    }
    Err(format!("adresse refusée (HTTPS requis) : {url}"))
}

fn agent(global: Option<Duration>) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(global)
        .timeout_connect(Some(DELAI_CONNEXION))
        .timeout_recv_response(Some(DELAI_CONNEXION))
        .user_agent(format!("Projekt/{}", crate::version()))
        .build()
        .into()
}

/// Télécharge un petit texte (le manifeste) dans le délai court.
pub fn telecharger_texte(url: &str, max: u64) -> Result<String, String> {
    url_autorisee(url)?;
    let mut reponse = agent(Some(DELAI_MANIFESTE)).get(url).call().map_err(|e| format!("{url} : {e}"))?;
    reponse
        .body_mut()
        .with_config()
        .limit(max)
        .read_to_string()
        .map_err(|e| format!("{url} : {e}"))
}

/// Télécharge une archive en mémoire, en refusant d'aller au-delà de `taille` octets annoncés.
/// L'archive n'est écrite nulle part avant sa vérification.
pub fn telecharger_octets(url: &str, taille: u64, progression: &Progression) -> Result<Vec<u8>, String> {
    url_autorisee(url)?;
    progression.total.store(taille, Ordering::Relaxed);
    progression.recu.store(0, Ordering::Relaxed);
    let mut reponse = agent(Some(DELAI_ARCHIVE)).get(url).call().map_err(|e| format!("{url} : {e}"))?;
    let mut lecteur = reponse.body_mut().with_config().limit(taille + 1).reader();
    let mut octets = Vec::with_capacity(taille.min(1 << 30) as usize);
    let mut tampon = vec![0u8; 64 * 1024];
    loop {
        let n = lecteur.read(&mut tampon).map_err(|e| format!("téléchargement interrompu : {e}"))?;
        if n == 0 {
            break;
        }
        octets.extend_from_slice(&tampon[..n]);
        progression.recu.store(octets.len() as u64, Ordering::Relaxed);
        if octets.len() as u64 > taille {
            return Err(format!("l'archive dépasse la taille annoncée ({taille} octets)"));
        }
    }
    Ok(octets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seuls_https_et_la_machine_locale_sont_acceptes() {
        assert!(url_autorisee("https://projekt.jibaymcs.fr/mises-a-jour/latest.json").is_ok());
        assert!(url_autorisee("http://127.0.0.1:5000/latest.json").is_ok());
        assert!(url_autorisee("http://localhost/x").is_ok());
        assert!(url_autorisee("http://[::1]:80/x").is_ok());
        assert!(url_autorisee("http://projekt.jibaymcs.fr/x").is_err());
        assert!(url_autorisee("http://127.0.0.1@evil.example/x").is_err());
        assert!(url_autorisee("ftp://x/y").is_err());
        assert!(url_autorisee("file:///etc/passwd").is_err());
    }
}
