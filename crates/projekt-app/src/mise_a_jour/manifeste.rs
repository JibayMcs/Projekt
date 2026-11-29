//! Manifeste de version (`latest.json`) : analyse, comparaison semver, choix de l'archive de la
//! plateforme, et vérification d'une archive (taille, SHA-256, signature ed25519).

use std::collections::BTreeMap;

use base64::Engine as _;
use ring::digest;
use ring::signature::{ED25519, UnparsedPublicKey};
use semver::Version;
use serde::Deserialize;

/// Clé publique ed25519 (32 octets, base64) qui vérifie les archives publiées par la CI.
pub const CLE_PUBLIQUE: &str = "rQBs9pm5+zw9xf7HnT8M4AIDoJa4yUbmlEwjoz6+5qo=";

/// Taille maximale acceptée pour le manifeste lui-même.
pub const TAILLE_MAX_MANIFESTE: u64 = 1 << 20;

/// Archive d'une plateforme.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Archive {
    pub url: String,
    /// SHA-256 de l'archive, en hexadécimal.
    pub sha256: String,
    /// Taille de l'archive en octets.
    pub taille: u64,
    /// Signature ed25519 (base64) des octets de l'archive.
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifeste {
    pub version: String,
    #[serde(default)]
    pub date: String,
    /// Notes de version, en markdown.
    #[serde(default)]
    pub notes: String,
    /// Page de la version (nouveautés, téléchargement).
    #[serde(default)]
    pub page: String,
    #[serde(default)]
    pub assets: BTreeMap<String, Archive>,
}

impl Manifeste {
    /// Version annoncée, au format semver.
    pub fn version_semver(&self) -> Result<Version, String> {
        lire_version(&self.version)
    }

    /// Archive de la plateforme courante, si le manifeste en publie une.
    pub fn archive(&self) -> Option<&Archive> {
        plateforme().and_then(|p| self.assets.get(p))
    }
}

/// Identifiant de la plateforme dans `assets` (`None` : pas d'archive publiée pour elle).
pub fn plateforme() -> Option<&'static str> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x64")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x64")
    } else {
        None
    }
}

fn lire_version(texte: &str) -> Result<Version, String> {
    Version::parse(texte.trim().trim_start_matches('v')).map_err(|e| format!("version « {texte} » invalide : {e}"))
}

/// Analyse le texte JSON d'un manifeste et valide sa version.
pub fn analyser(texte: &str) -> Result<Manifeste, String> {
    let m: Manifeste = serde_json::from_str(texte).map_err(|e| format!("manifeste illisible : {e}"))?;
    m.version_semver()?;
    Ok(m)
}

/// La version `candidate` est-elle strictement plus récente que `courante` ?
pub fn est_plus_recente(candidate: &str, courante: &str) -> Result<bool, String> {
    Ok(lire_version(candidate)? > lire_version(courante)?)
}

/// SHA-256 en hexadécimal minuscule.
pub fn sha256_hex(octets: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, octets).as_ref())
}

pub(super) fn hex(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

/// Décode une clé publique ed25519 en base64 (32 octets).
pub fn decoder_cle(base64: &str) -> Result<Vec<u8>, String> {
    let cle = base64::engine::general_purpose::STANDARD
        .decode(base64.trim())
        .map_err(|e| format!("clé publique illisible : {e}"))?;
    if cle.len() == 32 { Ok(cle) } else { Err(format!("clé publique de {} octets au lieu de 32", cle.len())) }
}

/// Vérifie taille, SHA-256 puis signature ed25519 des `octets` d'une archive. Rien n'est écrit :
/// l'archive reste inutilisée tant que cette vérification n'a pas réussi.
pub fn verifier_archive(octets: &[u8], archive: &Archive, cle_publique: &[u8]) -> Result<(), String> {
    if octets.len() as u64 != archive.taille {
        return Err(format!("taille de l'archive incorrecte : {} octets reçus, {} annoncés", octets.len(), archive.taille));
    }
    let attendu = archive.sha256.trim().to_ascii_lowercase();
    if sha256_hex(octets) != attendu {
        return Err("SHA-256 de l'archive incorrect".into());
    }
    let signature = base64::engine::general_purpose::STANDARD
        .decode(archive.signature.trim())
        .map_err(|e| format!("signature illisible : {e}"))?;
    UnparsedPublicKey::new(&ED25519, cle_publique)
        .verify(octets, &signature)
        .map_err(|_| "signature de l'archive invalide".to_string())
}

#[cfg(test)]
pub(super) mod essais {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    /// Paire de clés de test, déterministe. Renvoie (clé publique brute, paire).
    pub fn cles() -> (Vec<u8>, Ed25519KeyPair) {
        let paire = Ed25519KeyPair::from_seed_unchecked(&[7u8; 32]).unwrap();
        (paire.public_key().as_ref().to_vec(), paire)
    }

    /// Décrit `octets` comme une archive correctement signée.
    pub fn archive_signee(octets: &[u8], url: &str) -> Archive {
        let (_, paire) = cles();
        Archive {
            url: url.into(),
            sha256: sha256_hex(octets),
            taille: octets.len() as u64,
            signature: base64::engine::general_purpose::STANDARD.encode(paire.sign(octets).as_ref()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::essais::*;
    use super::*;

    const EXEMPLE: &str = r#"{"version":"0.4.0","date":"2026-12-01","notes":"- mieux","page":"https://x/n/",
        "assets":{"windows-x64":{"url":"https://x/a.zip","sha256":"ab","taille":3,"signature":"c2ln"},
                  "linux-x64":{"url":"https://x/a.tar.gz","sha256":"cd","taille":4,"signature":"c2ln"}}}"#;

    #[test]
    fn la_cle_publique_integree_est_valide() {
        assert_eq!(decoder_cle(CLE_PUBLIQUE).unwrap().len(), 32);
        assert!(decoder_cle("AAAA").is_err());
    }

    #[test]
    fn les_versions_se_comparent_en_semver() {
        assert!(est_plus_recente("0.4.0", "0.3.0").unwrap());
        assert!(est_plus_recente("0.10.0", "0.9.9").unwrap());
        assert!(est_plus_recente("v1.0.0", "1.0.0-rc.1").unwrap());
        assert!(!est_plus_recente("0.3.0", "0.3.0").unwrap());
        assert!(!est_plus_recente("0.2.9", "0.3.0").unwrap());
        assert!(est_plus_recente("abc", "0.3.0").is_err());
    }

    #[test]
    fn le_manifeste_s_analyse() {
        let m = analyser(EXEMPLE).unwrap();
        assert_eq!(m.version, "0.4.0");
        assert_eq!(m.notes, "- mieux");
        assert_eq!(m.assets.len(), 2);
        assert_eq!(m.assets["linux-x64"].taille, 4);
        if let Some(p) = plateforme() {
            assert!(m.archive().is_some(), "{p}");
        }
    }

    #[test]
    fn un_manifeste_invalide_est_refuse() {
        assert!(analyser("pas du json").is_err());
        assert!(analyser(r#"{"version":"x.y"}"#).is_err());
        assert!(analyser(r#"{"date":"2026-12-01"}"#).is_err());
        // Champs facultatifs absents : accepté.
        assert!(analyser(r#"{"version":"1.2.3"}"#).unwrap().assets.is_empty());
    }

    #[test]
    fn une_archive_bien_signee_est_acceptee() {
        let (cle, _) = cles();
        let donnees = b"contenu de l'archive";
        let a = archive_signee(donnees, "http://x/a");
        assert!(verifier_archive(donnees, &a, &cle).is_ok());
    }

    #[test]
    fn un_sha_une_taille_ou_une_signature_invalides_sont_refuses() {
        let (cle, _) = cles();
        let donnees = b"contenu de l'archive";
        let bonne = archive_signee(donnees, "http://x/a");

        let mut a = bonne.clone();
        a.sha256 = sha256_hex(b"autre chose");
        assert!(verifier_archive(donnees, &a, &cle).unwrap_err().contains("SHA-256"));

        let mut a = bonne.clone();
        a.taille += 1;
        assert!(verifier_archive(donnees, &a, &cle).unwrap_err().contains("taille"));

        // Octets modifiés, SHA et taille recalculés : seule la signature les arrête.
        let falsifie = b"contenu de l'archivE";
        let mut a = bonne.clone();
        a.sha256 = sha256_hex(falsifie);
        assert!(verifier_archive(falsifie, &a, &cle).unwrap_err().contains("signature"));

        // Signature d'une autre clé.
        let autre = ring::signature::Ed25519KeyPair::from_seed_unchecked(&[9u8; 32]).unwrap();
        let mut a = bonne.clone();
        a.signature = base64::engine::general_purpose::STANDARD.encode(autre.sign(donnees).as_ref());
        assert!(verifier_archive(donnees, &a, &cle).unwrap_err().contains("signature"));

        let mut a = bonne;
        a.signature = "pas du base64 !".into();
        assert!(verifier_archive(donnees, &a, &cle).is_err());
    }
}
