//! Choice of the interface language: detection of the system language and saved preference.
//!
//! By decreasing priority: the `--lang` option of the command line, the `PROJEKT_LANG`
//! environment variable, the preference saved in `language.txt`, then the system language
//! (French if the system is in French, English otherwise).

use std::path::Path;

use crate::{LANGUAGES, Language};

/// Environment variable that forces the language (`fr` or `en`).
pub const LANGUAGE_VARIABLE: &str = "PROJEKT_LANG";

/// POSIX locale variables, by decreasing priority.
const LOCALE_VARIABLES: [&str; 3] = ["LC_ALL", "LC_MESSAGES", "LANG"];

/// File of the preference, in the Projekt configuration folder.
const FILE_PREFERENCE: &str = "language.txt";

/// Language of the catalog with this code (case and surrounding spaces ignored).
pub fn find_language(code: &str) -> Option<&'static Language> {
    let code = code.trim();
    LANGUAGES.iter().find(|l| l.code.eq_ignore_ascii_case(code))
}

/// Language to use for a locale name (`fr_FR.UTF-8`, `fr-CA`, `en_US`, `C`...): French for
/// any French locale, English for everything else.
pub fn language_of_locale(locale: &str) -> &'static str {
    let french = locale.trim().get(..2).is_some_and(|p| p.eq_ignore_ascii_case("fr"));
    if french { "fr" } else { "en" }
}

/// Language of the system, from the environment (`env` reads a variable) and the locale given
/// by the operating system (Windows only): `PROJEKT_LANG` if valid, then `os_locale`, then the
/// first non-empty variable among `LC_ALL`, `LC_MESSAGES` and `LANG`; English without any.
pub fn detect_from(env: impl Fn(&str) -> Option<String>, os_locale: Option<&str>) -> &'static str {
    if let Some(language) = env(LANGUAGE_VARIABLE).as_deref().and_then(find_language) {
        return language.code;
    }
    let set = |v: &String| !v.trim().is_empty();
    os_locale
        .map(str::to_string)
        .filter(set)
        .or_else(|| LOCALE_VARIABLES.iter().find_map(|name| env(name).filter(set)))
        .map_or("en", |locale| language_of_locale(&locale))
}

/// Locale of the user as given by the operating system. `None` outside Windows, where the
/// environment variables are the reference.
#[cfg(windows)]
pub fn system_locale() -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, length: i32) -> i32;
    }
    // LOCALE_NAME_MAX_LENGTH.
    let mut buffer = [0u16; 85];
    // SAFETY: the buffer is writable and its exact length is given to the function.
    let written = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
    // The count includes the final zero; 0 means failure.
    let length = usize::try_from(written).ok().filter(|n| *n > 1)? - 1;
    Some(String::from_utf16_lossy(buffer.get(..length)?))
}

/// Locale of the user as given by the operating system. `None` outside Windows, where the
/// environment variables are the reference.
#[cfg(not(windows))]
pub fn system_locale() -> Option<String> {
    None
}

fn process_env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// Language of the system of this process (see [`detect_from`]).
pub fn system_language() -> &'static str {
    detect_from(process_env, system_locale().as_deref())
}

/// Language of a launch: `forced` (command line), else `PROJEKT_LANG`, else the saved
/// preference, else the system language.
pub fn resolve(forced: Option<&str>, preference: Preference, env: impl Fn(&str) -> Option<String>, os_locale: Option<&str>) -> &'static str {
    if let Some(language) = forced.and_then(find_language) {
        return language.code;
    }
    let variable = env(LANGUAGE_VARIABLE);
    match preference {
        Preference::Language(code) if variable.as_deref().and_then(find_language).is_none() => code,
        _ => detect_from(env, os_locale),
    }
}

/// Language chosen by the user, saved in `language.txt` (`auto`, `fr` or `en`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Preference {
    /// Follow the language of the system.
    #[default]
    Auto,
    /// Code of a language of [`LANGUAGES`].
    Language(&'static str),
}

impl Preference {
    /// Reads the content of the file; anything unknown means [`Preference::Auto`].
    pub fn from_text(text: &str) -> Self {
        find_language(text).map_or(Self::Auto, |l| Self::Language(l.code))
    }

    /// Value written in the file.
    pub fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Language(code) => code,
        }
    }

    /// Preference saved in the configuration folder ([`Preference::Auto`] if there is none).
    pub fn load(folder_config: &Path) -> Self {
        std::fs::read_to_string(folder_config.join(FILE_PREFERENCE)).map(|t| Self::from_text(&t)).unwrap_or_default()
    }

    /// Saves the preference, creating the configuration folder if needed.
    pub fn save(self, folder_config: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(folder_config)?;
        std::fs::write(folder_config.join(FILE_PREFERENCE), format!("{}\n", self.code()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| pairs.iter().find(|(n, _)| *n == name).map(|(_, v)| v.to_string())
    }

    #[test]
    fn a_french_locale_gives_french_any_other_english() {
        for locale in ["fr", "fr_FR.UTF-8", "fr-CA", "FR_be"] {
            assert_eq!(language_of_locale(locale), "fr", "{locale}");
        }
        for locale in ["en_US.UTF-8", "de_DE", "C", "POSIX", "", "é"] {
            assert_eq!(language_of_locale(locale), "en", "{locale}");
        }
    }

    #[test]
    fn the_locale_variables_are_read_in_order() {
        assert_eq!(detect_from(env(&[]), None), "en");
        assert_eq!(detect_from(env(&[("LANG", "fr_FR.UTF-8")]), None), "fr");
        assert_eq!(detect_from(env(&[("LC_MESSAGES", "en_GB"), ("LANG", "fr_FR")]), None), "en");
        assert_eq!(detect_from(env(&[("LC_ALL", "fr_FR"), ("LC_MESSAGES", "en_GB"), ("LANG", "en_US")]), None), "fr");
        // An empty variable is ignored.
        assert_eq!(detect_from(env(&[("LC_ALL", ""), ("LANG", "fr_FR")]), None), "fr");
    }

    #[test]
    fn the_system_locale_comes_before_the_variables() {
        assert_eq!(detect_from(env(&[("LANG", "en_US")]), Some("fr-FR")), "fr");
        assert_eq!(detect_from(env(&[("LANG", "fr_FR")]), Some("en-US")), "en");
    }

    #[test]
    fn projekt_lang_comes_first() {
        assert_eq!(detect_from(env(&[("PROJEKT_LANG", "en"), ("LC_ALL", "fr_FR")]), Some("fr-FR")), "en");
        assert_eq!(detect_from(env(&[("PROJEKT_LANG", "fr"), ("LANG", "en_US")]), None), "fr");
        // An unknown value is ignored.
        assert_eq!(detect_from(env(&[("PROJEKT_LANG", "xx"), ("LANG", "fr_FR")]), None), "fr");
    }

    #[test]
    fn command_line_then_variable_then_preference_then_system() {
        let french = Preference::Language("fr");
        let system = [("LANG", "fr_FR")];
        let forced_env = [("PROJEKT_LANG", "en"), ("LANG", "fr_FR")];
        assert_eq!(resolve(Some("fr"), Preference::Language("en"), env(&forced_env), None), "fr");
        assert_eq!(resolve(None, french, env(&forced_env), None), "en");
        assert_eq!(resolve(None, Preference::Language("en"), env(&system), None), "en");
        assert_eq!(resolve(None, Preference::Auto, env(&system), None), "fr");
        assert_eq!(resolve(None, french, env(&[("PROJEKT_LANG", "xx"), ("LANG", "en_US")]), None), "fr");
    }

    #[test]
    fn the_preference_is_saved_and_read_back() {
        let folder = std::env::temp_dir().join(format!("projekt-i18n-preference-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(Preference::load(&folder), Preference::Auto);
        for preference in [Preference::Language("en"), Preference::Language("fr"), Preference::Auto] {
            preference.save(&folder).unwrap();
            assert_eq!(std::fs::read_to_string(folder.join("language.txt")).unwrap().trim(), preference.code());
            assert_eq!(Preference::load(&folder), preference);
        }
        std::fs::write(folder.join("language.txt"), "klingon").unwrap();
        assert_eq!(Preference::load(&folder), Preference::Auto);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
