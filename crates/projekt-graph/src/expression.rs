//! Expressions: a small Rhai formula that computes a parameter.
//!
//! An [`Expression`] sits on a binding key (`scale`, `color.r`...) and takes the place of a
//! [`crate::Binding`] there. The user writes `sin(time) * 0.5 + ch("Analyse", "kick")`: a node is
//! cited by its name, always as the quoted first argument of `ch`. The names are resolved to node
//! ids when the expression is set, and from then on the ids are authoritative: renaming a node
//! rewrites the text, copying it remaps the ids, and removing it leaves an id that designates
//! nothing (the engine reports it) until the removal is undone.
//!
//! This crate knows nothing of the language but its lexical form (strings, comments), which is
//! enough to find the citations. The compilation and the errors of the formula itself belong to
//! the engine.
//!
//! `cell("Lyrics", row, "column")` cites a `channels.table` node the same way, to read one of its
//! cells. See `docs/dev/td/expressions.md`.

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::{Graph, GraphError, Node, NodeId, NodeKindDef, ParamKind, PortType, registry, split_binding_key};

/// Name of the function that reads a channel of another node.
pub const CHANNEL_FUNCTION: &str = "ch";
/// Name of the function that reads a cell of a table node.
pub const CELL_FUNCTION: &str = "cell";
/// Kind of the table node, the only one [`CELL_FUNCTION`] can cite.
pub const KIND_TABLE: &str = "channels.table";

/// Formula of a parameter, and the nodes it cites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Expression {
    /// Text the user sees and edits.
    pub text: String,
    /// Node of each citation of the text, in order. `None`: the node is not in this project (an
    /// expression pasted or imported without its source). An id absent from the graph is a
    /// removed node, back if the removal is undone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Option<NodeId>>,
}

/// A node name quoted in a text: `"LFO"` in `ch("LFO", "value")`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Citation {
    /// The name, escapes decoded.
    pub name: String,
    /// Bytes of the literal, quotes included.
    pub span: Range<usize>,
    /// Cited by [`CELL_FUNCTION`]: the node is a table.
    pub table: bool,
}

impl Expression {
    /// Longest text accepted from the user, in characters.
    pub const MAX_LENGTH: usize = 4096;
    /// Highest number of citations of an expression.
    pub const MAX_SOURCES: usize = 64;

    /// Ids of the cited nodes, whether they are still in the graph or not.
    pub fn source_ids(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.sources.iter().flatten().copied()
    }

    /// The text to compile: each cited name is replaced by its index in `sources`, padded with
    /// spaces so that the error positions stay those of `text`. Copies of an expression have the
    /// same one, whatever their nodes: they are compiled once.
    pub fn indexed_text(&self) -> String {
        let mut out = self.text.clone();
        for (i, c) in citations(&self.text).unwrap_or_default().iter().enumerate().rev() {
            let width = self.text[c.span.clone()].chars().count();
            out.replace_range(c.span.clone(), &format!("{i:<width$}"));
        }
        out
    }

    /// Replaces the node of each citation by what `f` gives for it (its current node, if any,
    /// and the citation).
    pub fn remap(&mut self, mut f: impl FnMut(Option<NodeId>, &Citation) -> Option<NodeId>) {
        let cited = citations(&self.text).unwrap_or_default();
        self.sources.resize(cited.len(), None);
        for (source, c) in self.sources.iter_mut().zip(&cited) {
            *source = f(*source, c);
        }
    }

    /// Follows the renaming of the node `id`; returns true if the text changed.
    pub(crate) fn rename(&mut self, id: NodeId, old: &str, new: &str) -> bool {
        let cited = citations(&self.text).unwrap_or_default();
        let mut changed = false;
        for (source, c) in self.sources.iter().zip(&cited).rev() {
            let suffix = format!("#{}", id.0);
            // `#12` alone does not hold the name; `name#12` keeps its precision.
            if *source != Some(id) || c.name == suffix {
                continue;
            }
            let explicit = c.name != old && c.name.ends_with(&suffix);
            let name = if explicit { format!("{new}{suffix}") } else { new.to_string() };
            if name != c.name {
                self.text.replace_range(c.span.clone(), &quote(&name));
                changed = true;
            }
        }
        changed
    }

    /// The text can be read, with one source per citation.
    fn validate(&self) -> Result<Vec<Citation>, GraphError> {
        if self.text.trim().is_empty() {
            return Err(GraphError::ExpressionEmpty);
        }
        let cited = citations(&self.text)?;
        if cited.len() != self.sources.len() {
            return Err(GraphError::ExpressionSourceCount { cited: cited.len(), sources: self.sources.len() });
        }
        Ok(cited)
    }
}

/// `name` as a string literal of the language.
pub fn quote(name: &str) -> String {
    let mut out = String::from("\"");
    for c in name.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Splits the key of an expression into the parameter and the index of its component: the keys
/// of [`split_binding_key`], plus `x`, `y` and `z` for the components of a vector.
pub fn split_expression_key(key: &str) -> (&str, Option<usize>) {
    if let (param, Some(i)) = split_binding_key(key) {
        return (param, Some(i));
    }
    match key.rsplit_once('.') {
        Some((param, "x")) => (param, Some(0)),
        Some((param, "y")) => (param, Some(1)),
        Some((param, "z")) => (param, Some(2)),
        _ => (key, None),
    }
}

/// Nodes cited by a text, in order. An error if a call of `ch` does not start with a name between
/// double quotes: a computed name could not be followed.
pub fn citations(text: &str) -> Result<Vec<Citation>, GraphError> {
    let mut s = Scanner { chars: text.char_indices().collect(), len: text.len(), i: 0 };
    let mut found = vec![];
    // Depth of the braces of each `${ ... }` being read, innermost last.
    let mut interpolations: Vec<usize> = vec![];
    while let Some(c) = s.peek(0) {
        match c {
            '/' if s.peek(1) == Some('/') => s.skip_line(),
            '/' if s.peek(1) == Some('*') => s.skip_block_comment(),
            '"' => {
                s.string();
            }
            '\'' => s.skip_char(),
            '#' if matches!(s.peek(1), Some('"' | '#')) => s.skip_raw_string(),
            '`' => {
                s.i += 1;
                if s.template() {
                    interpolations.push(0);
                }
            }
            '{' => {
                s.i += 1;
                if let Some(depth) = interpolations.last_mut() {
                    *depth += 1;
                }
            }
            '}' => {
                s.i += 1;
                match interpolations.last_mut() {
                    // End of the `${ ... }`: the rest of the template string follows.
                    Some(0) => {
                        if !s.template() {
                            interpolations.pop();
                        }
                    }
                    Some(depth) => *depth -= 1,
                    None => {}
                }
            }
            c if c.is_alphanumeric() || c == '_' => {
                let start = s.i;
                while s.peek(0).is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    s.i += 1;
                }
                let word: String = s.chars[start..s.i].iter().map(|(_, c)| c).collect();
                if word != CHANNEL_FUNCTION && word != CELL_FUNCTION {
                    continue;
                }
                let end = s.i;
                s.skip_spaces();
                if s.peek(0) != Some('(') {
                    s.i = end;
                    continue;
                }
                s.i += 1;
                s.skip_spaces();
                // `x.ch("y")` would pass `x` as the node; `0..ch("A", "b")` is a range.
                let method = s.chars[..start].iter().rev().map(|(_, c)| *c).find(|c| !c.is_whitespace()) == Some('.')
                    && !s.chars[..start].iter().rev().map(|(_, c)| *c).filter(|c| !c.is_whitespace()).take(2).all(|c| c == '.');
                let from = s.byte();
                let name = if s.peek(0) == Some('"') && !method { s.string() } else { None };
                let to = s.byte();
                s.skip_spaces();
                match name {
                    Some(name) if s.peek(0) == Some(',') => found.push(Citation { name, span: from..to, table: word == CELL_FUNCTION }),
                    _ => return Err(GraphError::ExpressionSourceNotQuoted),
                }
            }
            _ => s.i += 1,
        }
    }
    Ok(found)
}

/// Reads the lexical elements of the language that can hide or hold a citation.
struct Scanner {
    chars: Vec<(usize, char)>,
    len: usize,
    i: usize,
}

impl Scanner {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.i + ahead).map(|(_, c)| *c)
    }

    /// Byte offset of the current character.
    fn byte(&self) -> usize {
        self.chars.get(self.i).map_or(self.len, |(b, _)| *b)
    }

    fn skip_spaces(&mut self) {
        while self.peek(0).is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    fn skip_line(&mut self) {
        while self.peek(0).is_some_and(|c| c != '\n') {
            self.i += 1;
        }
    }

    /// Block comments nest.
    fn skip_block_comment(&mut self) {
        let mut depth = 0;
        while let Some(c) = self.peek(0) {
            match (c, self.peek(1)) {
                ('/', Some('*')) => {
                    depth += 1;
                    self.i += 2;
                }
                ('*', Some('/')) => {
                    depth -= 1;
                    self.i += 2;
                    if depth == 0 {
                        return;
                    }
                }
                _ => self.i += 1,
            }
        }
    }

    /// Character literal: `'a'`, `'\''`.
    fn skip_char(&mut self) {
        self.i += 1;
        while let Some(c) = self.peek(0) {
            self.i += if c == '\\' { 2 } else { 1 };
            if c == '\'' || c == '\n' {
                return;
            }
        }
    }

    /// Raw string: `#"..."#`, with any number of `#`.
    fn skip_raw_string(&mut self) {
        let mut hashes = 0;
        while self.peek(0) == Some('#') {
            hashes += 1;
            self.i += 1;
        }
        if self.peek(0) != Some('"') {
            return;
        }
        self.i += 1;
        while let Some(c) = self.peek(0) {
            self.i += 1;
            if c == '"' && (0..hashes).all(|k| self.peek(k) == Some('#')) {
                self.i += hashes;
                return;
            }
        }
    }

    /// Text of a template string, up to its end (false) or to the next `${` (true).
    fn template(&mut self) -> bool {
        while let Some(c) = self.peek(0) {
            self.i += 1;
            match c {
                // A doubled backtick is a backtick of the text.
                '`' if self.peek(0) == Some('`') => self.i += 1,
                '`' => return false,
                '$' if self.peek(0) == Some('{') => {
                    self.i += 1;
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// String literal between double quotes, decoded. `None` (after skipping it) when it is not
    /// terminated or holds an escape the language does not have.
    fn string(&mut self) -> Option<String> {
        self.i += 1;
        let mut out = Some(String::new());
        let mut push = |c: Option<char>| match (c, &mut out) {
            (Some(c), Some(o)) => o.push(c),
            _ => out = None,
        };
        loop {
            let c = self.peek(0)?;
            self.i += 1;
            match c {
                // A doubled quote is a quote of the text.
                '"' if self.peek(0) == Some('"') => {
                    self.i += 1;
                    push(Some('"'));
                }
                '"' => return out,
                '\n' => return None,
                '\\' => {
                    let e = self.peek(0)?;
                    self.i += 1;
                    let digits = match e {
                        'x' => 2,
                        'u' => 4,
                        'U' => 8,
                        _ => {
                            push(match e {
                                'n' => Some('\n'),
                                'r' => Some('\r'),
                                't' => Some('\t'),
                                '\\' | '"' | '\'' => Some(e),
                                _ => None,
                            });
                            continue;
                        }
                    };
                    let mut code = Some(0u32);
                    for _ in 0..digits {
                        let digit = self.peek(0).and_then(|c| c.to_digit(16));
                        if digit.is_some() {
                            self.i += 1;
                        }
                        code = code.zip(digit).and_then(|(n, d)| n.checked_mul(16)?.checked_add(d));
                    }
                    push(code.and_then(char::from_u32));
                }
                c => push(Some(c)),
            }
        }
    }
}

fn has_channels(n: &Node) -> bool {
    registry().get(&n.kind).is_some_and(|d| d.outputs.iter().any(|o| o.type_ == PortType::Channels))
}

fn is_table(n: &Node) -> bool {
    n.kind == KIND_TABLE
}

/// True if `cited` designates `n`: its name, `#id` or `name#id`.
fn designates(cited: &str, n: &Node) -> bool {
    cited == n.name
        || cited.strip_suffix(&format!("#{}", n.id.0)).is_some_and(|name| name.is_empty() || name == n.name)
}

/// True if an expression can compute the key `key` of a node of this kind: any parameter but a
/// list of points, a component of a colour or of a vector.
fn accepts(def: &NodeKindDef, key: &str) -> Result<bool, GraphError> {
    let (param, component) = split_expression_key(key);
    let pd = def.param(param).ok_or_else(|| GraphError::UnknownParam { kind: def.id.clone(), param: param.to_string() })?;
    let colour = split_binding_key(key).1.is_some();
    // Copies of a replicator are made once per change of the graph; structural nodes are never
    // evaluated.
    let evaluated = !def.structural && def.id != crate::replicator::KIND_REPLICATOR;
    Ok(evaluated
        && match (component, pd.type_) {
            (None, kind) => kind != ParamKind::Points,
            (Some(_), ParamKind::Color) => colour,
            (Some(i), ParamKind::Vec2) => !colour && i < 2,
            (Some(_), ParamKind::Vec3) => !colour,
            _ => false,
        })
}

impl Graph {
    /// Node with a Channels output that `name` designates for an expression of the level `level`
    /// (`None`: the root). A name is looked up at this level only, like the source of a binding;
    /// two nodes of the same name make it ambiguous, and `name#id` then tells them apart.
    pub fn expression_source(&self, level: Option<NodeId>, name: &str) -> Result<NodeId, GraphError> {
        self.named_source(level, name, has_channels, GraphError::ExpressionSourceWithoutChannels)
    }

    /// Node that the citation `c` designates for an expression of the level `level`: the rules of
    /// [`Graph::expression_source`], among the table nodes for `cell`.
    pub fn cited_source(&self, level: Option<NodeId>, c: &Citation) -> Result<NodeId, GraphError> {
        if c.table {
            self.named_source(level, &c.name, is_table, GraphError::ExpressionSourceNotTable)
        } else {
            self.expression_source(level, &c.name)
        }
    }

    fn named_source(
        &self,
        level: Option<NodeId>,
        name: &str,
        fits: fn(&Node) -> bool,
        unfit: fn(String) -> GraphError,
    ) -> Result<NodeId, GraphError> {
        // A node whose whole name looks like `name#id` comes before the node of that id.
        let named: Vec<&Node> = self.children(level).filter(|n| n.name == name).collect();
        let found = if named.is_empty() { self.children(level).filter(|n| designates(name, n)).collect() } else { named };
        let sources: Vec<&Node> = found.iter().copied().filter(|n| fits(n)).collect();
        match sources.as_slice() {
            [n] => Ok(n.id),
            [] if !found.is_empty() => Err(unfit(name.to_string())),
            [] if self.nodes().any(|n| designates(name, n)) => Err(GraphError::ExpressionSourceElsewhere(name.to_string())),
            [] => Err(GraphError::ExpressionSourceNotFound(name.to_string())),
            many => {
                let choices: Vec<String> = many.iter().map(|n| quote(&format!("{}#{}", n.name, n.id.0))).collect();
                Err(GraphError::ExpressionSourceAmbiguous { name: name.to_string(), choices: choices.join(", ") })
            }
        }
    }

    /// Reads the text of an expression for the key `key` of `node`, its cited names resolved:
    /// what [`crate::Command::SetExpression`] takes.
    ///
    /// A name the current expression of this key already cites keeps its node, even if another
    /// node has taken the same name since: editing a formula never changes what it reads.
    pub fn parse_expression(&self, node: NodeId, key: &str, text: &str) -> Result<Expression, GraphError> {
        let n = self.node(node).ok_or(GraphError::UnknownNode(node))?;
        if text.chars().count() > Expression::MAX_LENGTH {
            return Err(GraphError::ExpressionTooLong(Expression::MAX_LENGTH));
        }
        let cited = citations(text)?;
        if cited.len() > Expression::MAX_SOURCES {
            return Err(GraphError::ExpressionTooManySources(Expression::MAX_SOURCES));
        }
        let previous = n.expressions.get(key);
        let known: Vec<Citation> = previous.map(|e| citations(&e.text).unwrap_or_default()).unwrap_or_default();
        let sources = cited
            .iter()
            .map(|c| {
                let kept = known
                    .iter()
                    .zip(previous.into_iter().flat_map(|e| &e.sources))
                    .find(|(k, _)| k.name == c.name && k.table == c.table)
                    .and_then(|(_, s)| s.filter(|s| self.node(*s).is_some()));
                match kept {
                    Some(id) => Ok(Some(id)),
                    None => self.cited_source(n.parent, c).map(Some),
                }
            })
            .collect::<Result<_, GraphError>>()?;
        Ok(Expression { text: text.to_string(), sources })
    }

    /// Node cited as `name` (`id` where the expression comes from) for an expression pasted at
    /// the level `level` without that node: the same node if it is still there under this name
    /// (the paste may happen in another project, where the id is another node), otherwise the one
    /// the name designates, if any.
    pub fn pasted_source(&self, level: Option<NodeId>, id: Option<NodeId>, c: &Citation) -> Option<NodeId> {
        let fits = if c.table { is_table } else { has_channels };
        id.filter(|id| self.node(*id).is_some_and(|n| n.parent == level && designates(&c.name, n) && fits(n)))
            .or_else(|| self.cited_source(level, c).ok())
    }

    /// Validates the expression of the key `key` of `node`: a parameter it can compute, and for
    /// each cited node still in the graph, the rules of a binding (same level, a Channels output,
    /// no cycle).
    pub(crate) fn check_expression(&self, node: NodeId, key: &str, e: &Expression) -> Result<(), GraphError> {
        let n = self.node(node).ok_or(GraphError::UnknownNode(node))?;
        let def = registry().get(&n.kind).ok_or_else(|| GraphError::UnknownNodeKind(n.kind.clone()))?;
        if !accepts(def, key)? {
            return Err(GraphError::ExpressionNotAllowed(key.to_string()));
        }
        let cited = e.validate()?;
        for (c, source) in cited.iter().zip(&e.sources) {
            let Some(src) = source.and_then(|s| self.node(s)) else { continue };
            if src.parent != n.parent {
                return Err(GraphError::ExpressionSourceElsewhere(c.name.clone()));
            }
            if !has_channels(src) {
                return Err(GraphError::ExpressionSourceWithoutChannels(c.name.clone()));
            }
            if c.table && !is_table(src) {
                return Err(GraphError::ExpressionSourceNotTable(c.name.clone()));
            }
            if src.id == node || self.reaches(node, src.id) {
                return Err(GraphError::ExpressionCycle(c.name.clone()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
