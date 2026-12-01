//! Parser of the catalog files: a flat subset of TOML.
//!
//! ```toml
//! # comment
//! menu.help.check_updates = "Rechercher les mises à jour"
//! toast.saved = "Enregistré : {name}"
//! ```
//!
//! - one `key = "value"` per line, the key is made of `a-z`, `0-9`, `_` and `.` (dots are
//!   plain characters: the table is flat);
//! - the value is a TOML basic string on one line, with the escapes `\\`, `\"`, `\n`, `\t`,
//!   `\r` and `\u{XXXX}`;
//! - blank lines and `#` comment lines are ignored.

use std::fmt;

/// Error of a catalog file, with its line.
#[derive(Debug, PartialEq, Eq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

/// Entries `(key, value)` of a catalog file, in file order.
pub fn parse(content: &str) -> Result<Vec<(String, String)>, ParseError> {
    let mut out = Vec::new();
    for (i, line) in content.lines().enumerate() {
        let err = |message: &str| ParseError { line: i + 1, message: message.to_string() };
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line.split_once('=').ok_or_else(|| err("expected `key = \"value\"`"))?;
        let key = key.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.') {
            return Err(err("invalid key (use a-z, 0-9, `_` and `.`)"));
        }
        if key.starts_with('.') || key.ends_with('.') || key.contains("..") {
            return Err(err("invalid key (empty segment)"));
        }
        let value = value.trim();
        let inner = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .ok_or_else(|| err("the value must be a string between double quotes"))?;
        out.push((key.to_string(), unescape(inner).map_err(|m| err(&m))?));
    }
    Ok(out)
}

fn unescape(s: &str) -> Result<String, String> {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Err("unescaped quote inside the value".into()),
            '\\' => match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('u') => {
                    if chars.next() != Some('{') {
                        return Err("expected `\\u{XXXX}`".into());
                    }
                    let mut hex = String::new();
                    loop {
                        match chars.next() {
                            Some('}') => break,
                            Some(h) => hex.push(h),
                            None => return Err("unterminated `\\u{`".into()),
                        }
                    }
                    let ch = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).ok_or("invalid code point")?;
                    out.push(ch);
                }
                Some(other) => return Err(format!("unknown escape `\\{other}`")),
                None => return Err("trailing backslash".into()),
            },
            c => out.push(c),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_entries_and_escapes() {
        let got = parse("# c\n\na.b_c = \"x \\\"y\\\" \\\\ \\n é {n}\"\nz = \"\"\n").unwrap();
        assert_eq!(got, vec![("a.b_c".into(), "x \"y\" \\ \n é {n}".into()), ("z".into(), String::new())]);
    }

    #[test]
    fn rejects_malformed_lines() {
        assert_eq!(parse("a = b").unwrap_err().line, 1);
        assert!(parse("A = \"x\"").is_err());
        assert!(parse("a = \"x\" y\"").is_err());
        assert!(parse("a = \"\\q\"").is_err());
        assert!(parse("a..b = \"x\"").is_err());
    }
}
