//! Reading of the compile errors of a node. The engine keeps them as text: the messages of
//! wgpu (naga's codespan report, `error: msg` followed by `┌─ wgsl:LINE:COLUMN`) for WGSL,
//! and `glsl:LINE:COLUMN: msg` for the GLSL translated by naga. Lines are those of the entered
//! code, since the engine appends its preamble after it. The Rhai scripts report
//! `rhai:LINE:COLUMN: msg`.

/// A compile error located in the code: `line` is 1-based, `column` 1-based too (0 when unknown).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: Option<usize>,
    pub column: usize,
    pub message: String,
}

/// Splits the error text of a node into diagnostics. Errors without a location (the header
/// of a naga report, a message with no position) keep their text in `message`; a text that
/// matches no known shape becomes one diagnostic without location.
pub fn parse(error: &str) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    for raw in error.lines() {
        let line = raw.trim();
        if let Some(rest) = strip_severity(line) {
            out.push(Diagnostic { line: None, column: 0, message: rest.to_string() });
        } else if line.starts_with("glsl :") {
            out.push(Diagnostic { line: None, column: 0, message: line.to_string() });
        } else if let Some(rest) = line.strip_prefix("glsl:").or_else(|| line.strip_prefix("rhai:")) {
            // `glsl:LINE:COLUMN: message`, same shape for `rhai:`
            let mut parts = rest.splitn(3, ':');
            let (l, c, msg) = (parts.next(), parts.next(), parts.next());
            match (l.and_then(|l| l.trim().parse().ok()), c.and_then(|c| c.trim().parse().ok()), msg) {
                (Some(line), Some(column), Some(msg)) => {
                    out.push(Diagnostic { line: Some(line), column, message: msg.trim().to_string() })
                }
                _ => out.push(Diagnostic { line: None, column: 0, message: line.to_string() }),
            }
        } else if let Some(location) = line.strip_prefix("┌─ ") {
            // `┌─ wgsl:LINE:COLUMN`: attaches to the last message that has no location yet.
            let mut parts = location.rsplitn(3, ':');
            let column = parts.next().and_then(|c| c.trim().parse::<usize>().ok());
            let row = parts.next().and_then(|l| l.trim().parse::<usize>().ok());
            if let (Some(row), Some(column)) = (row, column) {
                match out.last_mut() {
                    Some(d) if d.line.is_none() => {
                        d.line = Some(row);
                        d.column = column;
                    }
                    _ => out.push(Diagnostic { line: Some(row), column, message: String::new() }),
                }
            }
        }
    }
    if out.is_empty() && !error.trim().is_empty() {
        out.push(Diagnostic { line: None, column: 0, message: error.trim().to_string() });
    }
    out
}

/// Text after `error: ` or `warning: ` (naga's codespan severities, possibly after the
/// `Shader validation` prefix of validation reports), or `None`.
fn strip_severity(line: &str) -> Option<&str> {
    let line = line.strip_prefix("Shader validation ").unwrap_or(line);
    line.strip_prefix("error: ").or_else(|| line.strip_prefix("warning: ")).map(str::trim)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wgsl_report_gives_location_and_message() {
        let error = "\nShader 'projekt.user_shader' parsing \nerror: expected ';', found '}'\n  ┌─ wgsl:3:14\n  │\n3 │     return 1.0 }\n  │              ^ expected ';'\n";
        assert_eq!(
            parse(error),
            vec![Diagnostic { line: Some(3), column: 14, message: "expected ';', found '}'".into() }]
        );
    }

    #[test]
    fn several_errors_and_a_validation_label() {
        let error = "Shader validation error: x\n  ┌─ projekt.user_shader:7:2\nerror: first\n  ┌─ wgsl:1:1\nerror: second without location";
        let d = parse(error);
        assert_eq!(d.len(), 3);
        assert_eq!(d[0].line, Some(7));
        assert_eq!(d[0].message, "x");
        assert_eq!(d[1], Diagnostic { line: Some(1), column: 1, message: "first".into() });
        assert_eq!(d[2], Diagnostic { line: None, column: 0, message: "second without location".into() });
    }

    #[test]
    fn glsl_messages() {
        assert_eq!(
            parse("glsl:12:5: unknown identifier\nglsl : header"),
            vec![
                Diagnostic { line: Some(12), column: 5, message: "unknown identifier".into() },
                Diagnostic { line: None, column: 0, message: "glsl : header".into() },
            ]
        );
    }

    #[test]
    fn rhai_messages() {
        assert_eq!(parse("rhai:3:7: Variable not found: x"), vec![Diagnostic { line: Some(3), column: 7, message: "Variable not found: x".into() }]);
    }

    #[test]
    fn unknown_text_is_kept_whole() {
        assert_eq!(parse("boom"), vec![Diagnostic { line: None, column: 0, message: "boom".into() }]);
        assert!(parse("  \n").is_empty());
    }
}
