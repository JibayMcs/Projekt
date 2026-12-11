//! Version manifest (`latest.json`): parsing, semver comparison, choice of the platform
//! archive, and verification of an archive (size, SHA-256, ed25519 signature).

use std::collections::BTreeMap;

use base64::Engine as _;
use ring::digest;
use ring::signature::{ED25519, UnparsedPublicKey};
use projekt_i18n::t;
use semver::Version;
use serde::Deserialize;

/// Public ed25519 key (32 bytes, base64) that verifies the archives published by the CI.
pub const PUBLIC_KEY: &str = "rQBs9pm5+zw9xf7HnT8M4AIDoJa4yUbmlEwjoz6+5qo=";

/// Maximum accepted size for the manifest itself.
pub const SIZE_MAX_MANIFEST: u64 = 1 << 20;

/// Archive of a platform.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Archive {
    pub url: String,
    /// SHA-256 of the archive, in hexadecimal.
    pub sha256: String,
    /// Size of the archive in bytes.
    #[serde(alias = "taille")]
    pub size: u64,
    /// ed25519 signature (base64) of the archive bytes.
    pub signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub date: String,
    /// Release notes in French, in markdown. The name stays `notes` for the versions already
    /// installed.
    #[serde(default)]
    pub notes: String,
    /// Release notes in English, in markdown (absent from the manifests of older releases).
    #[serde(default)]
    pub notes_en: String,
    /// Release page in French (news, download). Read by every version.
    #[serde(default)]
    pub page: String,
    /// Release page in English (absent from the manifests of older releases).
    #[serde(default)]
    pub page_en: String,
    #[serde(default)]
    pub assets: BTreeMap<String, Archive>,
}

impl Manifest {
    /// Announced version, in semver format.
    pub fn version_semver(&self) -> Result<Version, String> {
        read_version(&self.version)
    }

    /// Release notes in `language` (code such as `"fr"` or `"en"`), falling back to `notes`.
    pub fn notes_in(&self, language: &str) -> &str {
        if language == "en" && !self.notes_en.trim().is_empty() { &self.notes_en } else { &self.notes }
    }

    /// Release page in `language` (code such as `"fr"` or `"en"`), falling back to `page`.
    pub fn page_in(&self, language: &str) -> &str {
        if language == "en" && !self.page_en.trim().is_empty() { &self.page_en } else { &self.page }
    }

    /// Archive of the current platform, if the manifest publishes one.
    pub fn archive(&self) -> Option<&Archive> {
        platform().and_then(|p| self.assets.get(p))
    }
}

/// Platform identifier in `assets` (`None`: no archive published for it).
pub fn platform() -> Option<&'static str> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x64")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x64")
    } else {
        None
    }
}

fn read_version(text: &str) -> Result<Version, String> {
    Version::parse(text.trim().trim_start_matches('v')).map_err(|e| t!("update.error.invalid_version", version = text, error = e))
}

/// Parses the JSON text of a manifest and validates its version.
pub fn parse(text: &str) -> Result<Manifest, String> {
    let m: Manifest = serde_json::from_str(text).map_err(|e| t!("update.error.unreadable_manifest", error = e))?;
    m.version_semver()?;
    Ok(m)
}

/// Is the `candidate` version strictly newer than `current`?
pub fn is_newer(candidate: &str, current: &str) -> Result<bool, String> {
    Ok(read_version(candidate)? > read_version(current)?)
}

/// SHA-256 in lowercase hexadecimal.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, bytes).as_ref())
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|o| format!("{o:02x}")).collect()
}

/// Decodes a base64 public ed25519 key (32 bytes).
pub fn decode_key(base64: &str) -> Result<Vec<u8>, String> {
    let key = base64::engine::general_purpose::STANDARD
        .decode(base64.trim())
        .map_err(|e| t!("update.error.unreadable_key", error = e))?;
    if key.len() == 32 { Ok(key) } else { Err(t!("update.error.key_size", size = key.len())) }
}

/// Verifies size, SHA-256 then ed25519 signature of the `bytes` of an archive. Nothing is
/// written: the archive stays unused until this verification has succeeded.
pub fn verify_archive(bytes: &[u8], archive: &Archive, key_public: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 != archive.size {
        return Err(t!("update.error.archive_size", received = bytes.len(), announced = archive.size));
    }
    let expected = archive.sha256.trim().to_ascii_lowercase();
    if sha256_hex(bytes) != expected {
        return Err(t!("update.error.sha256"));
    }
    let signature = base64::engine::general_purpose::STANDARD
        .decode(archive.signature.trim())
        .map_err(|e| t!("update.error.unreadable_signature", error = e))?;
    UnparsedPublicKey::new(&ED25519, key_public)
        .verify(bytes, &signature)
        .map_err(|_| t!("update.error.invalid_signature"))
}

#[cfg(test)]
pub(super) mod fixtures {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    /// Deterministic test key pair. Returns (raw public key, pair).
    pub fn keys() -> (Vec<u8>, Ed25519KeyPair) {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7u8; 32]).unwrap();
        (pair.public_key().as_ref().to_vec(), pair)
    }

    /// Describes `bytes` as a correctly signed archive.
    pub fn signed_archive(bytes: &[u8], url: &str) -> Archive {
        let (_, pair) = keys();
        Archive {
            url: url.into(),
            sha256: sha256_hex(bytes),
            size: bytes.len() as u64,
            signature: base64::engine::general_purpose::STANDARD.encode(pair.sign(bytes).as_ref()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::*;
    use super::*;

    const EXAMPLE: &str = r#"{"version":"0.4.0","date":"2026-12-01","notes":"- better","page":"https://x/n/",
        "assets":{"windows-x64":{"url":"https://x/a.zip","sha256":"ab","taille":3,"signature":"c2ln"},
                  "linux-x64":{"url":"https://x/a.tar.gz","sha256":"cd","taille":4,"signature":"c2ln"}}}"#;

    #[test]
    fn the_embedded_public_key_is_valid() {
        assert_eq!(decode_key(PUBLIC_KEY).unwrap().len(), 32);
        assert!(decode_key("AAAA").is_err());
    }

    #[test]
    fn versions_are_compared_with_semver() {
        assert!(is_newer("0.4.0", "0.3.0").unwrap());
        assert!(is_newer("0.10.0", "0.9.9").unwrap());
        assert!(is_newer("v1.0.0", "1.0.0-rc.1").unwrap());
        assert!(!is_newer("0.3.0", "0.3.0").unwrap());
        assert!(!is_newer("0.2.9", "0.3.0").unwrap());
        assert!(is_newer("abc", "0.3.0").is_err());
    }

    #[test]
    fn the_manifest_is_parsed() {
        let m = parse(EXAMPLE).unwrap();
        assert_eq!(m.version, "0.4.0");
        assert_eq!(m.notes, "- better");
        assert_eq!(m.assets.len(), 2);
        assert_eq!(m.assets["linux-x64"].size, 4);
        if let Some(p) = platform() {
            assert!(m.archive().is_some(), "{p}");
        }
    }

    #[test]
    fn the_notes_follow_the_language() {
        let m = parse(r#"{"version":"1.2.3","notes":"- mieux","notes_en":"- better"}"#).unwrap();
        assert_eq!(m.notes_in("en"), "- better");
        assert_eq!(m.notes_in("fr"), "- mieux");
    }

    #[test]
    fn the_page_follows_the_language() {
        let m = parse(r#"{"version":"1.2.3","page":"https://x/nouveautes/","page_en":"https://x/en/nouveautes/"}"#).unwrap();
        assert_eq!(m.page_in("en"), "https://x/en/nouveautes/");
        assert_eq!(m.page_in("fr"), "https://x/nouveautes/");
        // Blank English page, or a manifest without one: the French page.
        let m = parse(r#"{"version":"1.2.3","page":"https://x/nouveautes/","page_en":" "}"#).unwrap();
        assert_eq!(m.page_in("en"), "https://x/nouveautes/");
        assert_eq!(parse(EXAMPLE).unwrap().page_in("en"), "https://x/n/");
    }

    #[test]
    fn a_manifest_without_english_notes_is_still_read() {
        let m = parse(EXAMPLE).unwrap();
        assert!(m.notes_en.is_empty());
        assert_eq!(m.notes_in("en"), "- better");
        assert_eq!(m.notes_in("fr"), "- better");
        // Blank English notes: same fallback.
        let m = parse(r#"{"version":"1.2.3","notes":"- mieux","notes_en":" "}"#).unwrap();
        assert_eq!(m.notes_in("en"), "- mieux");
    }

    #[test]
    fn an_invalid_manifest_is_rejected() {
        assert!(parse("not json").is_err());
        assert!(parse(r#"{"version":"x.y"}"#).is_err());
        assert!(parse(r#"{"date":"2026-12-01"}"#).is_err());
        // Optional fields missing: accepted.
        assert!(parse(r#"{"version":"1.2.3"}"#).unwrap().assets.is_empty());
    }

    #[test]
    fn a_properly_signed_archive_is_accepted() {
        let (key, _) = keys();
        let data = b"archive content";
        let a = signed_archive(data, "http://x/a");
        assert!(verify_archive(data, &a, &key).is_ok());
    }

    #[test]
    fn an_invalid_sha_size_or_signature_is_rejected() {
        let (key, _) = keys();
        let data = b"archive content";
        let right = signed_archive(data, "http://x/a");

        let mut a = right.clone();
        a.sha256 = sha256_hex(b"something else");
        assert!(verify_archive(data, &a, &key).unwrap_err().contains("SHA-256"));

        let mut a = right.clone();
        a.size += 1;
        assert!(verify_archive(data, &a, &key).unwrap_err().contains("taille"));

        // Modified bytes, SHA and size recomputed: only the signature stops them.
        let tampered = b"archive contenT";
        let mut a = right.clone();
        a.sha256 = sha256_hex(tampered);
        assert!(verify_archive(tampered, &a, &key).unwrap_err().contains("signature"));

        // Signature from another key.
        let other = ring::signature::Ed25519KeyPair::from_seed_unchecked(&[9u8; 32]).unwrap();
        let mut a = right.clone();
        a.signature = base64::engine::general_purpose::STANDARD.encode(other.sign(data).as_ref());
        assert!(verify_archive(data, &a, &key).unwrap_err().contains("signature"));

        let mut a = right;
        a.signature = "not base64 !".into();
        assert!(verify_archive(data, &a, &key).is_err());
    }
}
