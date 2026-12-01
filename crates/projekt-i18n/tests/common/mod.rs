//! Shared helpers of the source tests: walk the Rust files of the repository and extract
//! their string literals (comments skipped).
#![allow(dead_code)]

use std::path::{Path, PathBuf};

/// Root of the repository.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// Directories to scan: the paths of `PROJEKT_I18N_PATHS` (separated by spaces, relative to
/// the repository root) or, by default, `crates` and `plugins`.
pub fn scanned_paths() -> Vec<PathBuf> {
    let root = repo_root();
    match std::env::var("PROJEKT_I18N_PATHS") {
        Ok(v) if !v.trim().is_empty() => v.split_whitespace().map(|p| root.join(p)).collect(),
        _ => vec![root.join("crates"), root.join("plugins")],
    }
}

/// All the `.rs` files below the paths (a path may also be a file), sorted.
pub fn rust_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(p: &Path, out: &mut Vec<PathBuf>) {
        if p.is_file() {
            if p.extension().is_some_and(|e| e == "rs") {
                out.push(p.to_path_buf());
            }
            return;
        }
        let Ok(rd) = std::fs::read_dir(p) else { return };
        for e in rd.flatten() {
            let path = e.path();
            let name = e.file_name();
            let name = name.to_string_lossy();
            // This crate documents the macro with examples: it is not scanned.
            if matches!(name.as_ref(), "target" | ".git" | "node_modules" | "graphify-out" | "projekt-i18n") {
                continue;
            }
            walk(&path, out);
        }
    }
    let mut out = Vec::new();
    for p in paths {
        walk(p, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

/// A string literal of a source file.
pub struct Literal {
    pub line: usize,
    /// Byte offset of the opening quote.
    pub start: usize,
    /// Text between the quotes, escapes not interpreted.
    pub text: String,
    pub raw: bool,
}

/// String literals of a Rust source (comments and char literals skipped).
pub fn literals(src: &str) -> Vec<Literal> {
    let b = src.as_bytes();
    let mut out = Vec::new();
    let (mut i, mut line) = (0, 1);
    while i < b.len() {
        match b[i] {
            b'\n' => {
                line += 1;
                i += 1;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                // Block comments nest in Rust.
                let mut depth = 0;
                while i < b.len() {
                    if b[i..].starts_with(b"/*") {
                        depth += 1;
                        i += 2;
                    } else if b[i..].starts_with(b"*/") {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        if b[i] == b'\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                }
            }
            b'r' | b'b' if is_raw_start(b, i) => {
                let mut j = i;
                if b[j] == b'b' {
                    j += 1;
                }
                j += 1; // r
                let hashes = b[j..].iter().take_while(|&&c| c == b'#').count();
                let open = j + hashes + 1;
                let close = format!("\"{}", "#".repeat(hashes));
                let end = src[open..].find(&close).map(|e| e + open).unwrap_or(b.len());
                let text = src[open..end].to_string();
                out.push(Literal { line, start: open - 1, text: text.clone(), raw: true });
                line += text.matches('\n').count();
                i = end + close.len();
            }
            b'\'' => {
                // Char literal ('a', '\n', '"') or lifetime.
                if b.get(i + 1) == Some(&b'\\') {
                    let mut j = i + 2;
                    while j < b.len() && b[j] != b'\'' {
                        j += 1;
                    }
                    i = j + 1;
                } else if let Some(c) = src[i + 1..].chars().next() {
                    let after = i + 1 + c.len_utf8();
                    if b.get(after) == Some(&b'\'') {
                        i = after + 1;
                    } else {
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
            b'"' => {
                let mut j = i + 1;
                while j < b.len() && b[j] != b'"' {
                    if b[j] == b'\\' {
                        j += 1;
                    }
                    j += 1;
                }
                let j = j.min(b.len());
                let text = src[i + 1..j].to_string();
                out.push(Literal { line, start: i, text: text.clone(), raw: false });
                line += text.matches('\n').count();
                i = j + 1;
            }
            _ => i += 1,
        }
    }
    out
}

fn is_raw_start(b: &[u8], i: usize) -> bool {
    if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
        return false;
    }
    let mut j = i;
    if b[j] == b'b' {
        j += 1;
        if b.get(j) != Some(&b'r') {
            return false;
        }
    }
    if b.get(j) != Some(&b'r') {
        return false;
    }
    j += 1;
    while b.get(j) == Some(&b'#') {
        j += 1;
    }
    b.get(j) == Some(&b'"')
}

/// The source without the code under `#[cfg(test)]` that closes the file (the tests may
/// hold French sentences: they check the user-facing texts).
pub fn without_test_module(src: &str) -> &str {
    // Only an inline test module that closes the file (`#[cfg(test)] mod tests {`) is cut. A
    // `#[cfg(test)] mod tests;` declaration or a test-only item in the middle of the file does not
    // hide the code that follows it.
    let lines: Vec<&str> = src.split_inclusive('\n').collect();
    let mut offset = 0;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        if t.starts_with("#[cfg(test)]") || t.starts_with("#[cfg(all(test") {
            let next = lines.get(i + 1).map_or("", |l| l.trim_start());
            if next.starts_with("mod ") && next.contains('{') {
                return &src[..offset];
            }
        }
        offset += line.len();
    }
    src
}

/// The source with its comments replaced by spaces (newlines kept), strings untouched.
pub fn blank_comments(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = b.to_vec();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    out[i] = b' ';
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let mut depth = 0;
                while i < b.len() {
                    if b[i..].starts_with(b"/*") {
                        depth += 1;
                        out[i] = b' ';
                        out[i + 1] = b' ';
                        i += 2;
                    } else if b[i..].starts_with(b"*/") {
                        depth -= 1;
                        out[i] = b' ';
                        out[i + 1] = b' ';
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        if b[i] != b'\n' {
                            out[i] = b' ';
                        }
                        i += 1;
                    }
                }
            }
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                i += 1;
            }
            b'\'' if b.get(i + 1) == Some(&b'"') && b.get(i + 2) == Some(&b'\'') => i += 3,
            _ => i += 1,
        }
    }
    String::from_utf8(out).unwrap()
}
