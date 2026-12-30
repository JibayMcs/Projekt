//! `channels.table`: a CSV or TSV text, typed in or read from a file, parsed only when it
//! changes. The numeric columns of one row are its channels; all its cells are read by the
//! `cell` function of the expressions (see [`Operator::table`]).

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::files::{FileStamp, resolve_path, stamp};
use crate::{Context, OpResult, Operator, Params, operator};

/// Most data rows of a table.
pub(crate) const MAX_ROWS: usize = 10_000;
/// Most columns of a table: each numeric one is a channel.
pub(crate) const MAX_COLUMNS: usize = 128;
/// Largest text or file, in bytes.
pub(crate) const MAX_BYTES: u64 = 4 << 20;

/// A parsed table.
#[derive(Debug, Default, PartialEq)]
pub struct TableData {
    /// Unique name of each column.
    columns: Vec<String>,
    /// Data rows (the header excluded), each as long as `columns`.
    cells: Vec<Vec<String>>,
    /// Numeric columns: their index, and their value on each row (0 for an empty cell).
    numbers: Vec<(usize, Vec<f32>)>,
}

impl TableData {
    pub(crate) fn rows(&self) -> usize {
        self.cells.len()
    }

    pub(crate) fn column(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c == name)
    }

    pub(crate) fn cell(&self, row: usize, column: usize) -> Option<&str> {
        self.cells.get(row)?.get(column).map(String::as_str)
    }

    /// Channels of the row at `position` (from 0). With `looping`, the table repeats; otherwise
    /// the position stops at its ends. With `interpolate`, a position between two rows mixes
    /// them; otherwise it is the row below.
    fn channels(&self, position: f64, looping: bool, interpolate: bool) -> Vec<(String, f32)> {
        let rows = self.rows();
        let last = rows.saturating_sub(1) as f64;
        let mut position = if !position.is_finite() || rows == 0 {
            0.0
        } else if looping {
            position.rem_euclid(rows as f64)
        } else {
            position.clamp(0.0, last)
        };
        // A position computed as 1.9999999 is the row 2; `rem_euclid` can also give `rows`.
        if (position - position.round()).abs() < 1e-4 {
            position = position.round();
        }
        if position >= rows as f64 {
            position = 0.0;
        }
        if !interpolate {
            position = position.floor();
        }
        let row = position.floor() as usize;
        let next = if looping { (row + 1) % rows.max(1) } else { (row + 1).min(rows.saturating_sub(1)) };
        let t = position.fract() as f32;
        let mut out: Vec<(String, f32)> = self
            .numbers
            .iter()
            .map(|(column, values)| {
                let from = values.get(row).copied().unwrap_or(0.0);
                let to = values.get(next).copied().unwrap_or(from);
                (self.columns[*column].clone(), if t == 0.0 { from } else { from + (to - from) * t })
            })
            .collect();
        out.push(("row".to_string(), position as f32));
        out.push(("rows".to_string(), rows as f32));
        out
    }
}

/// Splits `text` into records of fields. A field that starts with `"` ends at the next lone `"`;
/// it can hold separators and line breaks, and `""` is a quote. Blank lines are skipped. `None`
/// as separator: one field per record.
fn records(text: &str, separator: Option<char>) -> Result<Vec<Vec<String>>, String> {
    let mut out = Vec::new();
    let mut record: Vec<String> = Vec::new();
    let mut field = String::new();
    // The current field was quoted: its text is kept as it is.
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let mut line = 1;
    let take = |field: &mut String, quoted: &mut bool| {
        let value = if *quoted { std::mem::take(field) } else { field.trim().to_string() };
        field.clear();
        *quoted = false;
        value
    };
    loop {
        let c = chars.next();
        match c {
            Some('"') if !quoted && field.trim().is_empty() => {
                field.clear();
                quoted = true;
                let start = line;
                loop {
                    match chars.next() {
                        Some('"') if chars.peek() == Some(&'"') => {
                            chars.next();
                            field.push('"');
                        }
                        Some('"') => break,
                        Some('\r') if chars.peek() == Some(&'\n') => {}
                        Some(c) => {
                            line += usize::from(c == '\n');
                            field.push(c);
                        }
                        None => return Err(projekt_i18n::t!("engine.table.open_quote", line = start)),
                    }
                }
            }
            Some(c) if Some(c) == separator => {
                record.push(take(&mut field, &mut quoted));
                if record.len() >= MAX_COLUMNS {
                    return Err(projekt_i18n::t!("engine.table.too_many_columns", max = MAX_COLUMNS));
                }
            }
            Some('\n' | '\r') | None => {
                if c == Some('\r') && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                line += 1;
                if !record.is_empty() || quoted || !field.trim().is_empty() {
                    record.push(take(&mut field, &mut quoted));
                    out.push(std::mem::take(&mut record));
                    // One more than the rows, for the header.
                    if out.len() > MAX_ROWS + 1 {
                        return Err(projekt_i18n::t!("engine.table.too_many_rows", max = MAX_ROWS));
                    }
                }
                field.clear();
                if c.is_none() {
                    return Ok(out);
                }
            }
            Some(c) => {
                // Spaces after a closing quote are not part of the field.
                if !quoted || !c.is_whitespace() {
                    field.push(c);
                }
            }
        }
    }
}

/// Separator of the first line, outside quotes: tab, `;`, `,` then `|`, in this order. `None`: a
/// single column.
fn detect_separator(text: &str) -> Option<char> {
    const CANDIDATES: [char; 4] = ['\t', ';', ',', '|'];
    let mut found = [false; 4];
    let mut quoted = false;
    let mut blank = true;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            '\n' | '\r' if !quoted && !blank => break,
            _ => {
                if !quoted && let Some(i) = CANDIDATES.iter().position(|s| *s == c) {
                    found[i] = true;
                }
            }
        }
        blank &= c.is_whitespace() && c != '\t';
    }
    CANDIDATES.iter().zip(found).find(|(_, f)| *f).map(|(c, _)| *c)
}

/// Number of a cell. With `comma`, `1,5` is 1.5.
fn number(cell: &str, comma: bool) -> Option<f32> {
    let value = if comma && cell.matches(',').count() == 1 && !cell.contains('.') {
        cell.replace(',', ".").parse::<f32>()
    } else {
        cell.parse::<f32>()
    };
    value.ok().filter(|x| x.is_finite())
}

/// Parses `text` with the separator choice of the node (0: detected).
fn parse(text: &str, separator: i32, header: bool) -> Result<TableData, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let separator = match separator {
        1 => Some(','),
        2 => Some(';'),
        3 => Some('\t'),
        4 => Some('|'),
        _ => detect_separator(text),
    };
    let mut cells = records(text, separator)?;
    let names = if header && !cells.is_empty() { cells.remove(0) } else { Vec::new() };
    if cells.len() > MAX_ROWS {
        return Err(projekt_i18n::t!("engine.table.too_many_rows", max = MAX_ROWS));
    }
    let width = cells.iter().map(Vec::len).max().unwrap_or(0).max(names.len());
    for row in &mut cells {
        row.resize(width, String::new());
    }
    // `row` and `rows` are channels of the node itself.
    let mut used: HashSet<String> = ["row", "rows"].map(String::from).into();
    let columns = (0..width)
        .map(|i| {
            let base = names.get(i).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| format!("col{}", i + 1));
            let mut name = base.clone();
            let mut n = 2;
            while !used.insert(name.clone()) {
                name = format!("{base}_{n}");
                n += 1;
            }
            name
        })
        .collect();
    let comma = separator != Some(',');
    let numbers = (0..width)
        .filter_map(|column| {
            let mut any = false;
            let values = cells
                .iter()
                .map(|row| {
                    let cell = row[column].trim();
                    if cell.is_empty() {
                        return Some(0.0);
                    }
                    any = true;
                    number(cell, comma)
                })
                .collect::<Option<Vec<f32>>>()?;
            any.then_some((column, values))
        })
        .collect();
    Ok(TableData { columns, cells, numbers })
}

/// Where the text comes from.
#[derive(PartialEq)]
enum Source {
    Text(String),
    File(PathBuf, FileStamp),
}

/// What the loaded table was parsed with.
#[derive(PartialEq)]
struct Key {
    source: Source,
    separator: i32,
    header: bool,
}

#[derive(Default)]
struct Table {
    loaded: Option<(Key, Result<Rc<TableData>, String>)>,
    /// Last table read without error: what `cell` reads.
    table: Option<Rc<TableData>>,
    info: Option<String>,
}

fn read(path: &Path) -> Result<String, String> {
    let unreadable = |e: std::io::Error| projekt_i18n::t!("engine.table.unreadable", path = path.display(), e = e);
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(unreadable)?;
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(unreadable)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(projekt_i18n::t!("engine.table.too_large", max = MAX_BYTES >> 20));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

impl Table {
    /// The table of the parameters, parsed again only when its text, file or options changed.
    fn load(&mut self, ctx: &Context<'_>) -> Result<Rc<TableData>, String> {
        let file = ctx.params.text("file");
        let source = if file.trim().is_empty() {
            Source::Text(ctx.params.text("text"))
        } else {
            let path = resolve_path(&file, ctx.project_folder);
            let print = stamp(&path);
            Source::File(path, print)
        };
        let key = Key { source, separator: ctx.params.int("separator"), header: ctx.params.bool("header") };
        if let Some((k, table)) = &self.loaded
            && *k == key
        {
            return table.clone();
        }
        let table = match &key.source {
            Source::Text(text) if text.len() as u64 > MAX_BYTES => {
                Err(projekt_i18n::t!("engine.table.too_large", max = MAX_BYTES >> 20))
            }
            Source::Text(text) => parse(text, key.separator, key.header),
            Source::File(path, _) => read(path).and_then(|text| parse(&text, key.separator, key.header)),
        }
        .map(Rc::new);
        self.loaded = Some((key, table.clone()));
        table
    }
}

impl Operator for Table {
    /// Fingerprint of the file: a save from an editor reloads the table.
    fn external_signature(&self, params: &Params<'_>, project_folder: Option<&Path>) -> u64 {
        use std::hash::{Hash, Hasher};
        let file = params.text("file");
        if file.trim().is_empty() {
            return 0;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        stamp(&resolve_path(&file, project_folder)).hash(&mut h);
        h.finish()
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        // On an error, the channels and the cells stay those of the last table read.
        let table = self.load(ctx);
        self.info = table.as_ref().ok().map(|t| {
            projekt_i18n::t!("engine.table.info", rows = t.rows(), columns = t.columns.len())
        });
        let table = table?;
        self.table = Some(table.clone());
        let position = if ctx.input("input").is_some() {
            let channel = ctx.params.text("channel");
            let value = if channel.trim().is_empty() {
                ctx.input("input").and_then(|i| i.value)
            } else {
                ctx.channel("input", &channel)
            };
            f64::from(value.ok_or_else(|| projekt_i18n::t!("engine.table.channel_missing", channel = channel))?)
        } else {
            f64::from(ctx.params.float("row"))
        };
        Ok(OpResult::Channels(table.channels(position, ctx.params.bool("loop"), ctx.params.bool("interpolate"))))
    }

    fn info(&self) -> Option<String> {
        self.info.clone()
    }

    fn table(&self) -> Option<Rc<TableData>> {
        self.table.clone()
    }
}

operator!("channels.table", Table);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;
    use crate::tests::*;
    use projekt_graph::{Command, Graph, GraphError, History, NodeId, ParamValue};

    fn table(text: &str) -> TableData {
        parse(text, 0, true).unwrap()
    }

    fn texts(t: &TableData, row: usize) -> Vec<&str> {
        (0..t.columns.len()).map(|c| t.cell(row, c).unwrap()).collect()
    }

    fn pairs(channels: &[(&str, f32)]) -> Vec<(String, f32)> {
        channels.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }

    #[test]
    fn separators_are_detected_or_chosen() {
        for text in ["a,b\n1,2\n", "a;b\r\n1;2\r\n", "a\tb\n1\t2", "a|b\n1|2\n", "\u{feff}\n\na,b\n\n1,2\n\n"] {
            let t = table(text);
            assert_eq!(t.columns, ["a", "b"], "{text:?}");
            assert_eq!(t.cells, [["1", "2"]], "{text:?}");
        }
        // A header without separator: one column, whatever the next lines hold.
        assert_eq!(texts(&table("lyrics\nHello, world; again\n"), 0), ["Hello, world; again"]);
        // Chosen: the detection does not apply.
        assert_eq!(parse("a;b,c\n", 1, true).unwrap().columns, ["a;b", "c"]);
        // Without header.
        let t = parse("x,1\ny,2", 0, false).unwrap();
        assert_eq!((t.columns.as_slice(), t.rows()), (&["col1".to_string(), "col2".to_string()][..], 2));
    }

    #[test]
    fn quoted_fields_keep_separators_quotes_and_line_breaks() {
        let t = table("title,text\n\"Intro, part 1\", \"He said \"\"go\"\"\r\nthen left\" \n\"  spaced  \",\"\"\n");
        assert_eq!(texts(&t, 0), ["Intro, part 1", "He said \"go\"\nthen left"]);
        assert_eq!(texts(&t, 1), ["  spaced  ", ""]);
        // A quote inside an unquoted field is a plain character.
        assert_eq!(texts(&table("a,b\n12\",x\n"), 0), ["12\"", "x"]);
        assert!(parse("a,b\n1,\"open\n2,3\n", 0, true).unwrap_err().contains('2'));
    }

    #[test]
    fn mixed_columns_and_decimal_comma() {
        let t = table("name;level;note;empty\nun;1,5;3;\ndeux;;x;\ntrois;-2.25;4;\n");
        // `note` holds a text, `empty` no number: only `level` is numeric.
        assert_eq!(t.numbers, [(1, vec![1.5, 0.0, -2.25])]);
        assert_eq!(t.cell(0, 1), Some("1,5"), "the text of a cell is kept as written");
        // With the comma as separator, it is not a decimal mark.
        assert!(table("a,b\n\"1,5\",2\n").numbers.iter().all(|(c, _)| *c == 1));
        assert!(table("a\tb\ninf\tNaN\n").numbers.is_empty());
    }

    #[test]
    fn column_names_are_unique_and_leave_row_and_rows_alone() {
        let t = table("row,a,a,,rows,extra\n1,2,3,4,5,6,7\n");
        assert_eq!(t.columns, ["row_2", "a", "a_2", "col4", "rows_2", "extra", "col7"]);
    }

    #[test]
    fn too_large_tables_are_refused() {
        let wide = vec!["1"; MAX_COLUMNS + 1].join(",");
        assert!(parse(&wide, 0, false).unwrap_err().contains(&MAX_COLUMNS.to_string()));
        assert_eq!(parse(&vec!["1"; MAX_COLUMNS].join(","), 0, false).unwrap().columns.len(), MAX_COLUMNS);
        let long = format!("h\n{}", "1\n".repeat(MAX_ROWS));
        assert_eq!(parse(&long, 0, true).unwrap().rows(), MAX_ROWS);
        assert!(parse(&format!("{long}1\n"), 0, true).is_err());
        assert!(parse(&"1\n".repeat(MAX_ROWS + 1), 0, false).is_err());
    }

    #[test]
    fn row_choice_loop_and_interpolation() {
        let t = table("name,x\na,10\nb,20\nc,40\n");
        let at = |p: f64, looping, interpolate| {
            let c = t.channels(p, looping, interpolate);
            assert_eq!(c[2], ("rows".to_string(), 3.0));
            (c[0].1, c[1].1)
        };
        assert_eq!(at(1.0, false, false), (20.0, 1.0));
        assert_eq!(at(1.9, false, false), (20.0, 1.0));
        assert_eq!(at(1.999_999, false, false), (40.0, 2.0));
        assert_eq!(at(-4.0, false, false), (10.0, 0.0));
        assert_eq!(at(9.0, false, true), (40.0, 2.0));
        assert_eq!(at(1.5, false, true), (30.0, 1.5));
        assert_eq!(at(4.0, true, false), (20.0, 1.0));
        assert_eq!(at(-1.0, true, false), (40.0, 2.0));
        // Between the last row and the first one of the loop.
        assert_eq!(at(2.5, true, true), (25.0, 2.5));
        assert_eq!(at(3.0, true, true), (10.0, 0.0));
        assert_eq!(at(f64::NAN, true, true), (10.0, 0.0));
        assert_eq!(table("x\n").channels(5.0, true, true), pairs(&[("row", 0.0), ("rows", 0.0)]));
    }

    fn node(h: &mut History, text: &str) -> NodeId {
        let n = add_node(h, "channels.table");
        param(h, n, "text", ParamValue::Text(text.into()));
        n
    }

    fn set(h: &mut History, node: NodeId, key: &str, text: &str) {
        let expression = h.graph().parse_expression(node, key, text).unwrap();
        h.apply(Command::SetExpression { node, param: key.into(), expression }).unwrap();
    }

    fn eval(e: &mut Engine, h: &History, nodes: &[NodeId]) {
        e.evaluate(h.graph(), 0.0, nodes).unwrap();
    }

    fn shown(e: &Engine, n: NodeId) -> &str {
        match e.bound_value(n, "text") {
            Some(ParamValue::Text(t)) => t,
            other => panic!("{other:?}, {:?}", e.warning(n)),
        }
    }

    #[test]
    fn the_chosen_row_becomes_channels_from_the_parameter_or_the_input() {
        let Some(mut e) = engine() else { return };
        let mut h = History::new(Graph::new());
        let n = node(&mut h, "name;x;y\na;1;2,5\nb;3;4\n");
        param(&mut h, n, "row", ParamValue::Float(1.0));
        eval(&mut e, &h, &[n]);
        assert_eq!(e.channels(n), pairs(&[("x", 3.0), ("y", 4.0), ("row", 1.0), ("rows", 2.0)]));
        let s = add_node(&mut h, "channels.constant");
        param(&mut h, s, "channels", ParamValue::Text("first = 0\nsecond = 0.5".into()));
        link(&mut h, s, n, "input");
        param(&mut h, n, "interpolate", ParamValue::Bool(true));
        // The first channel of the input, then the named one.
        eval(&mut e, &h, &[n]);
        assert_eq!(e.channels(n)[0], ("x".to_string(), 1.0));
        param(&mut h, n, "channel", ParamValue::Text("second".into()));
        eval(&mut e, &h, &[n]);
        assert_eq!(e.channels(n)[0], ("x".to_string(), 2.0));
        param(&mut h, n, "channel", ParamValue::Text("absent".into()));
        eval(&mut e, &h, &[n]);
        assert!(e.error(n).unwrap().contains("absent"));
        assert_eq!(e.channels(n)[0], ("x".to_string(), 2.0));
    }

    #[test]
    fn a_text_node_shows_a_cell_and_follows_the_table() {
        let Some(mut e) = engine() else { return };
        let mut h = History::new(Graph::new());
        let t = node(&mut h, "who,line\nAda,\"Hello, you\"\nBob,Bye\n");
        h.apply(Command::RenameNode { node: t, name: "Lyrics".into() }).unwrap();
        let text = add_node(&mut h, "texture.text");
        set(&mut h, text, "text", r#"cell("Lyrics", ch("Lyrics", "row"), "line")"#);
        eval(&mut e, &h, &[text]);
        assert_eq!(shown(&e, text), "Hello, you");
        assert!(e.read_rgba8(text).unwrap().pixels().any(|p| p.0[3] > 0));
        param(&mut h, t, "row", ParamValue::Float(1.0));
        eval(&mut e, &h, &[text]);
        assert_eq!(shown(&e, text), "Bye");
        // Only a text cell changes: the channels are the same, the expression follows anyway.
        param(&mut h, t, "text", ParamValue::Text("who,line\nAda,Hi\nBob,Ciao\n".into()));
        eval(&mut e, &h, &[text]);
        assert_eq!(shown(&e, text), "Ciao");

        h.apply(Command::RenameNode { node: t, name: "Credits \"end\"".into() }).unwrap();
        let written = &h.graph().node(text).unwrap().expressions["text"].text;
        assert_eq!(written, r#"cell("Credits \"end\"", ch("Credits \"end\"", "row"), "line")"#);
        eval(&mut e, &h, &[text]);
        assert_eq!(shown(&e, text), "Ciao");
        assert_eq!(e.warning(text), None);
    }

    #[test]
    fn cell_errors_name_what_is_missing() {
        let Some(mut e) = engine() else { return };
        let mut h = History::new(Graph::new());
        let t = node(&mut h, "line\nHi\n");
        h.apply(Command::RenameNode { node: t, name: "T".into() }).unwrap();
        let text = add_node(&mut h, "texture.text");
        for (formula, needle) in [
            (r#"cell("T", 1, "line")"#, "1"),
            (r#"cell("T", -1, "line")"#, "-1"),
            (r#"cell("T", 0, "absent")"#, "absent"),
        ] {
            set(&mut h, text, "text", formula);
            eval(&mut e, &h, &[text]);
            let warning = e.warning(text).unwrap_or_else(|| panic!("{formula}"));
            assert!(warning.contains(needle) && warning.contains('T'), "{formula}: {warning}");
        }
        set(&mut h, text, "text", r#"cell("T", 0, "line")"#);
        h.apply(Command::RemoveNode { node: t }).unwrap();
        eval(&mut e, &h, &[text]);
        assert!(e.warning(text).unwrap().contains('T'));
    }

    #[test]
    fn cell_only_cites_tables() {
        let mut h = History::new(Graph::new());
        let lfo = add_node(&mut h, "value.lfo");
        h.apply(Command::RenameNode { node: lfo, name: "Same".into() }).unwrap();
        let text = add_node(&mut h, "texture.text");
        let parse = |h: &History, f: &str| h.graph().parse_expression(text, "text", f);
        assert_eq!(parse(&h, r#"cell("Same", 0, "a")"#), Err(GraphError::ExpressionSourceNotTable("Same".into())));
        // A table of the same name: `cell` reads it, `ch` is now ambiguous.
        let t = node(&mut h, "a\n1\n");
        h.apply(Command::RenameNode { node: t, name: "Same".into() }).unwrap();
        assert_eq!(parse(&h, r#"cell("Same", 0, "a")"#).unwrap().sources, [Some(t)]);
        assert!(matches!(parse(&h, r#"ch("Same", "a")"#), Err(GraphError::ExpressionSourceAmbiguous { .. })));
    }

    #[test]
    fn a_file_replaces_the_text_and_is_read_again_when_it_changes() {
        let Some(mut e) = engine() else { return };
        let dir = std::env::temp_dir().join(format!("projekt-table-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("values.tsv");
        std::fs::write(&path, "x\tname\n7\tseven\n").unwrap();
        crate::files::expire_stamp(&path);
        let mut h = History::new(Graph::new());
        let n = node(&mut h, "x\n1\n");
        param(&mut h, n, "file", ParamValue::Text(path.display().to_string()));
        eval(&mut e, &h, &[n]);
        assert_eq!(e.channels(n)[0], ("x".to_string(), 7.0));
        std::fs::write(&path, "x\tname\n12\ttwelve\n").unwrap();
        crate::files::expire_stamp(&path);
        eval(&mut e, &h, &[n]);
        assert_eq!(e.channels(n)[0], ("x".to_string(), 12.0));
        // A file that disappears: error on the node, last values kept.
        std::fs::remove_file(&path).unwrap();
        crate::files::expire_stamp(&path);
        eval(&mut e, &h, &[n]);
        assert!(e.error(n).unwrap().contains("values.tsv"));
        assert_eq!(e.channels(n)[0], ("x".to_string(), 12.0));
        param(&mut h, n, "file", ParamValue::Text(String::new()));
        eval(&mut e, &h, &[n]);
        assert_eq!((e.error(n), e.channels(n)[0].clone()), (None, ("x".to_string(), 1.0)));
        let _ = std::fs::remove_dir_all(dir);
    }
}
