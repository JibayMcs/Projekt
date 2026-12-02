//! Pure text transformations of the editor (indentation, comments, brackets, find), on byte
//! offsets of the buffer. The widget converts them to and from egui's character indices.

/// Indentation unit inserted by Tab and by the automatic indentation.
pub const INDENT: &str = "    ";

/// Byte offset of the start of the line containing `at`.
pub fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |i| i + 1)
}

/// Byte offset of the end of the line containing `at` (the newline excluded).
pub fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |i| at + i)
}

/// Byte offset of the `line`-th line (0-based), or the text length if there are fewer lines.
pub fn offset_of_line(text: &str, line: usize) -> usize {
    if line == 0 {
        return 0;
    }
    text.match_indices('\n').nth(line - 1).map_or(text.len(), |(i, _)| i + 1)
}

/// Leading whitespace of a line.
fn leading_whitespace(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

/// Text inserted by Enter at `cursor`: a newline, the indentation of the current line, and one
/// more level when the text before the cursor opens a block. Between a `{` and its `}` the
/// closing brace goes on its own line, and the returned caret offset is placed on the middle
/// line. Returns `(inserted text, caret offset inside it)`.
pub fn newline(text: &str, cursor: usize) -> (String, usize) {
    let start = line_start(text, cursor);
    let indent = leading_whitespace(&text[start..cursor]).to_string();
    let before = text[..cursor].trim_end();
    let opens = before.ends_with(['{', '(', '[']);
    let inner = format!("{indent}{INDENT}");
    let between = text[..cursor].ends_with('{') && text[cursor..].starts_with('}');
    if between {
        let body = format!("\n{inner}\n{indent}");
        let caret = 1 + inner.len();
        (body, caret)
    } else {
        let body = if opens { format!("\n{inner}") } else { format!("\n{indent}") };
        let caret = body.len();
        (body, caret)
    }
}

/// Indents (`outdent == false`) or outdents the lines touched by the selection `start..end`.
/// Returns the new text and the new selection, covering the whole affected lines.
pub fn indent_lines(text: &str, start: usize, end: usize, outdent: bool) -> (String, usize, usize) {
    let first = line_start(text, start);
    let last = line_end(text, end);
    let block: Vec<String> = text[first..last]
        .split('\n')
        .map(|line| {
            if !outdent {
                if line.is_empty() { String::new() } else { format!("{INDENT}{line}") }
            } else {
                let removed = if line.starts_with(INDENT) {
                    INDENT.len()
                } else if line.starts_with('\t') {
                    1
                } else {
                    line.len() - line.trim_start_matches(' ').len()
                };
                line[removed..].to_string()
            }
        })
        .collect();
    let block = block.join("\n");
    let out = format!("{}{}{}", &text[..first], block, &text[last..]);
    (out, first, first + block.len())
}

/// Toggles the `//` comment of the lines touched by `start..end`. The comment goes at the
/// shallowest indentation of the non-blank lines. If all of them are already commented, the
/// comment marker is removed instead. Returns the new text and selection.
pub fn toggle_comment(text: &str, start: usize, end: usize) -> (String, usize, usize) {
    let first = line_start(text, start);
    let last = line_end(text, end);
    let lines: Vec<&str> = text[first..last].split('\n').collect();
    let non_blank = || lines.iter().filter(|l| !l.trim().is_empty());
    let all_commented = non_blank().all(|l| l.trim_start().starts_with("//"));
    let column = non_blank().map(|l| leading_whitespace(l).len()).min().unwrap_or(0);
    let edited: Vec<String> = lines
        .iter()
        .map(|l| {
            if l.trim().is_empty() {
                (*l).to_string()
            } else if all_commented {
                let indent = leading_whitespace(l);
                let rest = &l[indent.len() + 2..];
                let rest = rest.strip_prefix(' ').unwrap_or(rest);
                format!("{indent}{rest}")
            } else {
                format!("{}// {}", &l[..column], &l[column..])
            }
        })
        .collect();
    let joined = edited.join("\n");
    let out = format!("{}{}{}", &text[..first], joined, &text[last..]);
    let new_last = first + joined.len();
    (out, first, new_last)
}

/// Closing bracket paired with an opening one.
pub fn closer(c: char) -> Option<char> {
    match c {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        _ => None,
    }
}

/// Byte ranges of the occurrences of `query` (case sensitive, non overlapping).
pub fn find_matches(text: &str, query: &str) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    text.match_indices(query).map(|(i, m)| (i, i + m.len())).collect()
}

/// Byte offset of the character index `chars` (clamped to the text length).
pub fn char_to_byte(text: &str, chars: usize) -> usize {
    text.char_indices().nth(chars).map_or(text.len(), |(i, _)| i)
}

/// Character index of the byte offset `byte`.
pub fn byte_to_char(text: &str, byte: usize) -> usize {
    text[..byte.min(text.len())].chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newline_keeps_indentation() {
        let text = "fn f() {\n    let a = 1;";
        let (ins, caret) = newline(text, text.len());
        assert_eq!(ins, "\n    ");
        assert_eq!(caret, ins.len());
    }

    #[test]
    fn newline_after_opening_brace_indents_further() {
        let text = "fn f() {";
        assert_eq!(newline(text, text.len()).0, "\n    ");
        let text = "  if (x) {";
        assert_eq!(newline(text, text.len()).0, "\n      ");
    }

    #[test]
    fn newline_between_braces_splits_the_pair() {
        let text = "fn f() {}";
        let cursor = text.find('}').unwrap();
        let (ins, caret) = newline(text, cursor);
        assert_eq!(ins, "\n    \n");
        assert_eq!(&ins[caret..], "\n");
        assert_eq!(caret, 5);
    }

    #[test]
    fn indent_and_outdent_selected_lines() {
        let text = "a\n  b\nc";
        let (out, s, e) = indent_lines(text, 0, 5, false);
        assert_eq!(out, "    a\n      b\nc");
        assert_eq!((s, e), (0, 13));
        let (back, _, _) = indent_lines(&out, s, e, true);
        assert_eq!(back, text);
    }

    #[test]
    fn outdent_removes_at_most_one_level() {
        let (out, _, _) = indent_lines("      x\n\ty\nz", 0, 9, true);
        assert_eq!(out, "  x\ny\nz");
    }

    #[test]
    fn toggle_comment_round_trip() {
        let text = "    let a = 1;\n    let b = 2;\n";
        let (on, s, e) = toggle_comment(text, 0, text.len() - 1);
        assert_eq!(on, "    // let a = 1;\n    // let b = 2;\n");
        assert_eq!(&on[s..e], "    // let a = 1;\n    // let b = 2;");
        let (off, _, _) = toggle_comment(&on, s, e);
        assert_eq!(off, text);
    }

    #[test]
    fn toggle_comment_uses_shallowest_indent_and_skips_blank_lines() {
        let text = "  a\n\n    b";
        let (out, _, _) = toggle_comment(text, 0, text.len());
        assert_eq!(out, "  // a\n\n  //   b");
    }

    #[test]
    fn matches_and_offsets() {
        assert_eq!(find_matches("abcabc", "bc"), vec![(1, 3), (4, 6)]);
        assert!(find_matches("abc", "").is_empty());
        assert_eq!(offset_of_line("a\nbc\nd", 2), 5);
        assert_eq!(offset_of_line("a\nbc", 0), 0);
        assert_eq!(line_start("a\nbc", 3), 2);
        assert_eq!(line_end("a\nbc", 0), 1);
        assert_eq!(char_to_byte("éa", 1), 2);
        assert_eq!(byte_to_char("éa", 2), 1);
    }

    #[test]
    fn closers() {
        assert_eq!(closer('('), Some(')'));
        assert_eq!(closer('x'), None);
    }
}
