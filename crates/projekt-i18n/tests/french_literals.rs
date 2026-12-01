//! Fails when a French sentence is written as a string literal in the Rust sources instead
//! of living in the catalog (`locales/fr/*.toml`).
//!
//! It is a heuristic. A literal looks French when it
//! - holds an accented letter or a French guillemet, or
//! - has at least two words and one common French function word ("le", "des", "pour"...), or
//! - is passed straight to an egui text call (`ui.label("...")`, `.on_hover_text("...")`...), or
//! - is not an identifier (lowercase, no space) and one of its words is in `FRENCH_WORDS` of
//!   `scripts/check-english.sh` (the list that script uses for identifiers and comments).
//!
//! Skipped: comments, embedded shader code (multi-line literals with `{` and `;`), the `#[cfg(test)]` code that closes a file, `tests/` directories,
//! `tests.rs` files, and the exceptions listed in `tests/french_allowlist.txt` (one per line,
//! `path: exact text`, with a `#` comment saying why).
//!
//! `PROJEKT_I18N_PATHS="crates/projekt-app plugins"` restricts the scan to some paths (this is
//! how `scripts/check-english.sh` uses it).

mod common;

use std::collections::BTreeSet;

use common::*;

const STOPWORDS: &[&str] = &[
    "le", "la", "les", "des", "du", "une", "est", "et", "pour", "avec", "dans", "sur", "qui", "que", "sans", "sont", "ses", "aux",
    "cette", "ces", "mais", "ont", "pas", "plus", "peut", "sous", "elle", "entre", "chaque", "lors", "quand", "ou", "ne", "vers",
    "par", "au", "en", "il", "se", "ce", "sa", "son", "leur", "nom", "un",
];

fn french_words() -> BTreeSet<String> {
    let script = std::fs::read_to_string(repo_root().join("scripts/check-english.sh")).unwrap();
    let start = script.find("FRENCH_WORDS=\"").expect("FRENCH_WORDS in check-english.sh") + "FRENCH_WORDS=\"".len();
    let end = script[start..].find('"').unwrap() + start;
    script[start..end].split_whitespace().map(str::to_string).collect()
}

fn strip_accents(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' | 'ä' => 'a',
            'ù' | 'û' | 'ü' => 'u',
            'ô' | 'ö' => 'o',
            'î' | 'ï' => 'i',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Shader or other code embedded in a raw string: several lines with `{` and `;`.
fn looks_like_code(text: &str) -> bool {
    text.contains('\n') && text.contains('{') && text.contains(';')
}

fn looks_french(text: &str, words: &BTreeSet<String>) -> bool {
    if looks_like_code(text) {
        return false;
    }
    let text = &text.replace("non-", "non");
    if text.chars().any(|c| "éèêëàâùûôîïçœÉÈÊÀÂÇÔÎÙ«»’…".contains(c)) {
        return true;
    }
    let tokens: Vec<String> = text
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|t| !t.is_empty())
        .map(|t| strip_accents(&t.to_lowercase()))
        .collect();
    if text.contains(char::is_whitespace) && tokens.len() >= 2 && tokens.iter().any(|t| STOPWORDS.contains(&t.as_str())) {
        return true;
    }
    let identifier = !text.contains(char::is_whitespace) && !text.chars().any(|c| c.is_ascii_uppercase());
    !identifier && tokens.iter().any(|t| words.contains(t))
}

/// Calls that show their text argument to the user (egui widgets and the like): a literal
/// passed straight to one of them is an interface text, French or not, so it belongs to the
/// catalog even when no word of it is recognized as French ("Pause", "Copier").
const UI_CALLS: &[&str] = &[
    "ui.label(",
    "ui.heading(",
    "ui.button(",
    "ui.small_button(",
    "ui.menu_button(",
    "ui.hyperlink_to(",
    "ui.selectable_label(",
    "ui.collapsing(",
    "ui.colored_label(",
    "RichText::new(",
    "on_hover_text(",
    "on_disabled_hover_text(",
    "Button::new(",
    "ComboBox::from_label(",
    "Window::new(",
    "TextEdit::singleline(&mut value).hint_text(",
    "hint_text(",
    "with_title(",
];

/// True when the literal that starts at `start` is the first argument of a [`UI_CALLS`] call.
fn is_ui_text(src: &str, start: usize) -> bool {
    let before = src[..start].trim_end();
    UI_CALLS.iter().any(|c| before.ends_with(c))
}

#[test]
fn no_french_literal_outside_the_catalog() {
    let words = french_words();
    let root = repo_root();
    let allow: BTreeSet<String> = std::fs::read_to_string(root.join("crates/projekt-i18n/tests/french_allowlist.txt"))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| l.trim().to_string())
        .collect();
    let mut found = Vec::new();
    for f in rust_files(&scanned_paths()) {
        let rel = f.strip_prefix(&root).unwrap_or(&f).display().to_string();
        if rel.contains("/tests/") || rel.ends_with("/tests.rs") {
            continue;
        }
        let src = std::fs::read_to_string(&f).unwrap();
        let src = without_test_module(&src);
        for lit in literals(src) {
            let ui_text = !lit.raw && is_ui_text(src, lit.start) && lit.text.chars().filter(|c| c.is_alphabetic()).count() >= 2;
            if (ui_text || looks_french(&lit.text, &words)) && !allow.contains(&format!("{rel}: {}", lit.text.trim())) {
                let mut shown = lit.text.replace('\n', "\\n");
                if shown.chars().count() > 80 {
                    shown = shown.chars().take(77).collect::<String>() + "...";
                }
                found.push(format!("{rel}:{}: \"{shown}\"", lit.line));
            }
        }
    }
    assert!(
        found.is_empty(),
        "{} French literal(s) outside the catalog (move them to locales/fr/*.toml and use t!, or list a justified exception in tests/french_allowlist.txt):\n{}",
        found.len(),
        found.join("\n")
    );
}

#[test]
fn the_heuristic_recognizes_french() {
    let words = french_words();
    for s in ["Rechercher les mises à jour", "Nom du cadre", "Rayon", "le fichier", "Fichier"] {
        assert!(looks_french(s, &words), "{s}");
    }
    for s in ["texture.blur", "Open file", "{}x{}", "px", "no such file", "radius"] {
        assert!(!looks_french(s, &words), "{s}");
    }
}
