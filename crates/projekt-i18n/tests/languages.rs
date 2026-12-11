//! The languages have the same catalog files, with the same keys and placeholders, and a key
//! not translated yet falls back to French.
//! This file is its own process: changing the current language disturbs no other test.

use std::collections::{BTreeMap, BTreeSet};

use projekt_i18n::{LANGUAGES, catalog_of, parse, placeholders};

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

/// Keys and values of one catalog file.
fn entries(content: &str) -> BTreeMap<String, String> {
    parse(content).unwrap().into_iter().collect()
}

fn placeholder_set(text: &str) -> BTreeSet<String> {
    placeholders(text).into_iter().collect()
}

/// File by file, every language has exactly the French keys: nothing missing, nothing extra.
#[test]
fn every_file_has_the_same_keys_as_the_french_one() {
    let mut errors = Vec::new();
    for language in &LANGUAGES[1..] {
        for ((name, french), (_, translated)) in LANGUAGES[0].files.iter().zip(language.files) {
            let (french, translated) = (entries(french), entries(translated));
            let file = format!("{}/{name}.toml", language.code);
            errors.extend(french.keys().filter(|k| !translated.contains_key(*k)).map(|k| format!("{file}: missing key `{k}`")));
            errors.extend(translated.keys().filter(|k| !french.contains_key(*k)).map(|k| format!("{file}: `{k}` is not in the French file")));
        }
    }
    assert!(errors.is_empty(), "{} problem(s):\n{}", errors.len(), errors.join("\n"));
}

/// A translated text takes the same `{arguments}` as the French one.
#[test]
fn every_translation_has_the_french_placeholders() {
    let mut errors = Vec::new();
    for language in &LANGUAGES[1..] {
        for ((name, french), (_, translated)) in LANGUAGES[0].files.iter().zip(language.files) {
            let french = entries(french);
            for (key, text) in entries(translated) {
                let Some(original) = french.get(&key) else { continue };
                let (want, got) = (placeholder_set(original), placeholder_set(&text));
                if want != got {
                    errors.push(format!("{}/{name}.toml: `{key}` expects {want:?}, has {got:?}", language.code));
                }
            }
        }
    }
    assert!(errors.is_empty(), "{} problem(s):\n{}", errors.len(), errors.join("\n"));
}

/// The English style forbids em and en dashes (see `docs/dev/glossary-en.md`).
#[test]
fn english_texts_have_no_long_dash() {
    let english = LANGUAGES.iter().find(|l| l.code == "en").unwrap();
    let mut errors = Vec::new();
    for (name, content) in english.files {
        for (key, text) in entries(content) {
            if text.contains(['\u{2013}', '\u{2014}']) {
                errors.push(format!("en/{name}.toml: `{key}`: {text}"));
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
