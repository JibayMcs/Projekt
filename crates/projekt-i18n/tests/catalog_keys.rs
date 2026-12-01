//! No key missing, no orphan key: every `t!("key")` of the sources exists in the catalog with
//! the placeholders it is given, and every key of the catalog is used somewhere.

mod common;

use std::collections::BTreeSet;

use common::*;
use projekt_i18n::{catalog_of, placeholders};

/// A call `t!("key", a = ..., b = ...)` found in a source.
struct Call {
    file: String,
    line: usize,
    key: String,
    args: Vec<String>,
    /// False for the functions of [`KEY_FUNCTIONS`]: only the key is checked.
    checked_args: bool,
}

/// Functions that take a catalog key as their first argument (besides the `t!` macro): the key
/// must exist too.
const KEY_FUNCTIONS: &[&str] = &["label_of(", "translate(", "raw("];

/// Calls of `t!` (and `projekt_i18n::t!`) with a literal key; `bad` lists the calls whose
/// key is not a literal.
fn calls(files: &[std::path::PathBuf]) -> (Vec<Call>, Vec<String>, BTreeSet<String>) {
    let root = repo_root();
    let (mut calls, mut bad, mut literal_set) = (Vec::new(), Vec::new(), BTreeSet::new());
    for f in files {
        let src = blank_comments(&std::fs::read_to_string(f).unwrap());
        let name = f.strip_prefix(&root).unwrap_or(f).display().to_string();
        for lit in literals(&src) {
            literal_set.insert(lit.text.clone());
        }
        for func in KEY_FUNCTIONS {
            let mut from = 0;
            while let Some(p) = src[from..].find(func) {
                let at = from + p;
                from = at + func.len();
                let prev = src[..at].chars().next_back();
                if prev.is_some_and(|c| c.is_alphanumeric() || c == '_') || src[..at].ends_with("fn ") {
                    continue;
                }
                let rest = src[at + func.len()..].trim_start();
                // Only literal keys of the catalog shape (`area.name`): other arguments are computed.
                if let Some(body) = rest.strip_prefix('"') {
                    let key = &body[..body.find('"').unwrap_or(0)];
                    if key.contains('.') && key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.') {
                        let line = src[..at].matches('\n').count() + 1;
                        calls.push(Call { file: name.clone(), line, key: key.to_string(), args: Vec::new(), checked_args: false });
                    }
                }
            }
        }
        let b = src.as_bytes();
        let mut from = 0;
        while let Some(p) = src[from..].find("t!(") {
            let at = from + p;
            from = at + 3;
            if at > 0 && (b[at - 1].is_ascii_alphanumeric() || b[at - 1] == b'_') {
                continue; // `format!(`, `assert!(`...
            }
            let line = src[..at].matches('\n').count() + 1;
            let rest = src[at + 3..].trim_start();
            if !rest.starts_with('"') {
                bad.push(format!("{name}:{line}: the key of t! is not a string literal"));
                continue;
            }
            let body_start = src.len() - rest.len();
            let end = rest[1..].find('"').unwrap() + 1;
            let key = rest[1..end].to_string();
            // Arguments: split the rest of the call at depth 0.
            let mut depth = 1;
            let mut args = Vec::new();
            let mut part = String::new();
            let mut parts = Vec::new();
            let tail = &src[body_start + end + 1..];
            let mut chars = tail.chars().peekable();
            let mut in_str = false;
            while let Some(c) = chars.next() {
                if in_str {
                    part.push(c);
                    if c == '\\' {
                        if let Some(n) = chars.next() {
                            part.push(n);
                        }
                    } else if c == '"' {
                        in_str = false;
                    }
                    continue;
                }
                match c {
                    '"' => {
                        in_str = true;
                        part.push(c);
                    }
                    '(' | '[' | '{' => {
                        depth += 1;
                        part.push(c);
                    }
                    ')' | ']' | '}' => {
                        depth -= 1;
                        if depth == 0 {
                            parts.push(std::mem::take(&mut part));
                            break;
                        }
                        part.push(c);
                    }
                    ',' if depth == 1 => parts.push(std::mem::take(&mut part)),
                    c => part.push(c),
                }
            }
            for p in parts {
                let p = p.trim();
                if let Some((name, _)) = p.split_once('=') {
                    let name = name.trim();
                    if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                        args.push(name.to_string());
                    }
                }
            }
            calls.push(Call { file: name.clone(), line, key, args, checked_args: true });
        }
    }
    (calls, bad, literal_set)
}

#[test]
fn every_key_used_exists_with_its_placeholders() {
    let files = rust_files(&scanned_paths());
    assert!(!files.is_empty());
    let (calls, bad, _) = calls(&files);
    let catalog = catalog_of(0);
    let mut errors = bad;
    for c in &calls {
        match catalog.get(&c.key) {
            None => errors.push(format!("{}:{}: missing key `{}`", c.file, c.line, c.key)),
            Some(text) => {
                if !c.checked_args {
                    continue;
                }
                let want: BTreeSet<_> = placeholders(text).into_iter().collect();
                let got: BTreeSet<_> = c.args.iter().cloned().collect();
                if want != got {
                    errors.push(format!("{}:{}: `{}` expects {want:?}, called with {got:?}", c.file, c.line, c.key));
                }
            }
        }
    }
    assert!(errors.is_empty(), "{} problem(s):\n{}", errors.len(), errors.join("\n"));
}

/// Keys built at run time (`format!("node.{id}.label")`) are recognized by the text before
/// the first `{` of a literal, or by a literal that ends with a dot.
#[test]
fn every_key_of_the_catalog_is_used() {
    // Only meaningful on the whole repository.
    if std::env::var("PROJEKT_I18N_PATHS").is_ok_and(|v| !v.trim().is_empty()) {
        return;
    }
    let files = rust_files(&scanned_paths());
    let (_, _, literals) = calls(&files);
    let prefixes: Vec<&str> = literals
        .iter()
        .filter_map(|l| {
            let head = l.split('{').next().unwrap();
            let dynamic = l.contains('{') || l.ends_with('.');
            (dynamic && head.contains('.') && head.len() >= 4 && head.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_')).then_some(head)
        })
        .collect();
    let unused: Vec<_> = catalog_of(0)
        .keys()
        .filter(|k| !literals.contains(*k) && !prefixes.iter().any(|p| k.starts_with(p)))
        .collect();
    assert!(unused.is_empty(), "{} unused key(s):\n{}", unused.len(), unused.iter().map(|k| k.as_str()).collect::<Vec<_>>().join("\n"));
}

#[test]
fn no_key_is_the_prefix_of_another() {
    let keys: Vec<_> = catalog_of(0).keys().collect();
    for w in keys.windows(2) {
        assert!(!w[1].starts_with(&format!("{}.", w[0])), "`{}` is also a group of keys (`{}`)", w[0], w[1]);
    }
}

/// A literal shaped like a key (`area.name.sub`) in a catalog area, which is neither a key nor
/// the start of a family of keys, is a typo or a missing text, even when it goes through a
/// helper that the other tests do not know. The areas that are also node kind namespaces
/// (`audio.`, `texture.`...) are not checked here (only `t!` and the key functions are).
#[test]
fn no_unknown_key_like_literal() {
    const KIND_NAMESPACES: &[&str] = &["audio", "channels", "geometry", "output", "value", "component", "texture", "ableton"];
    let catalog = catalog_of(0);
    let areas: BTreeSet<&str> = catalog
        .keys()
        .filter_map(|k| k.split('.').next())
        .filter(|a| !KIND_NAMESPACES.contains(a))
        .collect();
    let files = rust_files(&scanned_paths());
    let root = repo_root();
    let mut errors = Vec::new();
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        let src = without_test_module(&src);
        let rel = f.strip_prefix(&root).unwrap_or(&f).display().to_string();
        if rel.contains("/tests/") || rel.ends_with("/tests.rs") {
            continue;
        }
        for lit in literals(src) {
            let t = &lit.text;
            let shaped = t.contains('.')
                && !t.starts_with('.')
                && !t.ends_with('.')
                && !t.contains("..")
                && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.');
            let file_name = ["txt", "json", "png", "toml", "md", "sh", "log", "tmp", "bin", "exe", "dll", "so", "zip", "tar", "gz", "sig"]
                .contains(&t.rsplit('.').next().unwrap());
            if !shaped || file_name || !areas.contains(t.split('.').next().unwrap()) {
                continue;
            }
            let is_prefix = catalog.keys().any(|k| k.starts_with(&format!("{t}.")));
            if !catalog.contains_key(t) && !is_prefix {
                errors.push(format!("{rel}:{}: `{t}` looks like a catalog key but is not in the catalog", lit.line));
            }
        }
    }
    assert!(errors.is_empty(), "{} problem(s):\n{}", errors.len(), errors.join("\n"));
}
