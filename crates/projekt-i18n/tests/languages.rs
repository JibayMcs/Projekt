//! The languages have the same catalog files, and a key not translated yet falls back to French.
//! This file is its own process: changing the current language disturbs no other test.

use std::collections::BTreeSet;

use projekt_i18n::{LANGUAGES, catalog_of, placeholders};

#[test]
fn french_is_first_and_every_language_has_the_same_files() {
    let codes: Vec<_> = LANGUAGES.iter().map(|l| l.code).collect();
    assert_eq!(codes, ["fr", "en"]);
    let names = |i: usize| LANGUAGES[i].files.iter().map(|(n, _)| *n).collect::<Vec<_>>();
    assert_eq!(names(0), names(1));
    // Every file on disk is registered.
    for language in LANGUAGES {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales").join(language.code);
        let on_disk: BTreeSet<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().path().file_stem().unwrap().to_string_lossy().into_owned())
            .collect();
        let registered: BTreeSet<String> = language.files.iter().map(|(n, _)| n.to_string()).collect();
        assert_eq!(on_disk, registered, "{}", language.code);
    }
}

/// A translated key exists in French, with the same placeholders.
#[test]
fn a_translation_matches_the_french_key() {
    let french = catalog_of(0);
    let mut errors = Vec::new();
    for (i, language) in LANGUAGES.iter().enumerate().skip(1) {
        for (key, text) in catalog_of(i) {
            match french.get(key) {
                None => errors.push(format!("{}: `{key}` is not a French key", language.code)),
                Some(original) => {
                    let set = |t: &str| placeholders(t).into_iter().collect::<BTreeSet<_>>();
                    if set(original) != set(text) {
                        errors.push(format!("{}: `{key}` expects {:?}, has {:?}", language.code, set(original), set(text)));
                    }
                }
            }
        }
    }
    assert!(errors.is_empty(), "{} problem(s):\n{}", errors.len(), errors.join("\n"));
}

#[test]
fn a_key_absent_from_english_falls_back_to_french() {
    assert!(projekt_i18n::set_language("en"));
    assert_eq!(projekt_i18n::language(), "en");
    // Whatever the progress of the translation, every French key gives a text, never itself.
    let english = catalog_of(1);
    for (key, french) in catalog_of(0) {
        let expected = english.get(key).unwrap_or(french);
        assert_eq!(projekt_i18n::raw(key), expected.as_str(), "{key}");
        assert!(projekt_i18n::has(key));
    }
    assert!(projekt_i18n::missing().is_empty());
    assert!(!projekt_i18n::set_language("xx"));
    assert_eq!(projekt_i18n::language(), "en");
}
