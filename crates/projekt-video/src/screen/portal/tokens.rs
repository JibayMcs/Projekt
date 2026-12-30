//! Restore tokens of the portal, kept in the configuration of the user (never in a project):
//! with them the desktop gives the same screen or window again without asking.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

/// JSON file `{ "<source>": "<token>" }`. A token serves once: each opening gives the next one.
pub struct TokenStore {
    path: Option<PathBuf>,
}

impl TokenStore {
    /// `<configuration>/projekt/screen-portal.json`.
    pub fn of_user() -> Self {
        Self { path: dirs::config_dir().map(|d| d.join("projekt").join("screen-portal.json")) }
    }

    #[cfg(test)]
    pub fn at(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    /// An absent or damaged file counts as empty: the desktop asks again.
    fn read(&self) -> BTreeMap<String, String> {
        let text = self.path.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
        text.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.read().remove(key)
    }

    /// Replaces the token of `key` (`None` forgets it). A failed write is not an error for the
    /// capture: the desktop will ask again next time.
    pub fn set(&self, key: &str, token: Option<&str>) {
        let mut all = self.read();
        let before = match token {
            Some(t) => all.insert(key.to_string(), t.to_string()),
            None => all.remove(key),
        };
        if before.as_deref() != token {
            let _ = self.write(&all);
        }
    }

    /// Written aside then renamed, readable by the user only.
    fn write(&self, all: &BTreeMap<String, String>) -> std::io::Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let Some(path) = &self.path else { return Ok(()) };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let aside = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&aside)?;
        file.write_all(serde_json::to_string_pretty(all)?.as_bytes())?;
        drop(file);
        std::fs::rename(&aside, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_kept_replaced_and_forgotten() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("projekt-test-tokens-{}", std::process::id()));
        let path = folder.join("nested").join("screen-portal.json");
        let store = TokenStore::at(path.clone());
        assert_eq!(store.get("portal"), None);
        store.set("portal", Some("one"));
        store.set("portal: 2", Some("two"));
        store.set("portal", Some("three"));
        let again = TokenStore::at(path.clone());
        assert_eq!(again.get("portal").as_deref(), Some("three"));
        assert_eq!(again.get("portal: 2").as_deref(), Some("two"));
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        again.set("portal", None);
        assert_eq!(store.get("portal"), None);
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(store.get("portal: 2"), None, "damaged file: empty");
        let _ = std::fs::remove_dir_all(folder);
    }
}
