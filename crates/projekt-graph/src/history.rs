//! Undo history: undo, redo, grouped continuous gestures, atomic batches.

use crate::{Applied, Command, Graph, GraphError, NodeId};

#[derive(Debug, Clone, PartialEq)]
enum GestureKey {
    Param(NodeId, String),
    Move(NodeId),
    Resize(NodeId),
    Binding(NodeId, String),
    Expression(NodeId, String),
    Custom(String),
}

/// Automatic grouping key for continuous gestures (inside an open group).
fn auto_key(cmd: &Command) -> Option<GestureKey> {
    match cmd {
        Command::SetParam { node, param, .. } => Some(GestureKey::Param(*node, param.clone())),
        Command::MoveNode { node, .. } => Some(GestureKey::Move(*node)),
        Command::ResizeNode { node, .. } => Some(GestureKey::Resize(*node)),
        Command::BindParam { node, param, .. } => Some(GestureKey::Binding(*node, param.clone())),
        Command::SetExpression { node, param, .. } => Some(GestureKey::Expression(*node, param.clone())),
        _ => None,
    }
}

/// Author of a history entry: the user (on-screen gesture, shortcuts) or an agent going
/// through the MCP server. Used to refuse an agent undoing a user gesture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Origin {
    #[default]
    User,
    Mcp,
}

impl Origin {
    /// Origin of an entry made of several modifications: the MCP wins, so that undoing by
    /// an agent stays refused as long as a user gesture is mixed in.
    fn merge(self, other: Origin) -> Origin {
        if self == Origin::Mcp || other == Origin::Mcp { Origin::Mcp } else { Origin::User }
    }
}

#[derive(Debug, Clone)]
struct Entry {
    forward: Command,
    inverse: Command,
    key: Option<GestureKey>,
    origin: Origin,
}

/// Owns the graph: every modification goes through here so it can be undone.
#[derive(Debug, Clone)]
pub struct History {
    graph: Graph,
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    group: Option<Vec<Entry>>,
    /// True right after a command with an explicit key: the next one may merge.
    merge_open: bool,
    /// Origin of the commands applied right now (see [`History::with_origin`]).
    origin: Origin,
}

impl History {
    pub fn new(graph: Graph) -> Self {
        Self { graph, undo: vec![], redo: vec![], group: None, merge_open: false, origin: Origin::User }
    }

    /// Runs `f` with `origin` as the origin of the applied commands, then restores the
    /// previous origin. A modification made outside this call belongs to the user.
    pub fn with_origin<R>(&mut self, origin: Origin, f: impl FnOnce(&mut History) -> R) -> R {
        let previous = std::mem::replace(&mut self.origin, origin);
        let result = f(self);
        self.origin = previous;
        result
    }

    /// Origin of the entry that `undo` would undo (open group included), `None` if nothing.
    pub fn origin_of_undo(&self) -> Option<Origin> {
        if let Some(g) = self.group.as_ref().filter(|g| !g.is_empty()) {
            return g.iter().map(|e| e.origin).reduce(Origin::merge);
        }
        self.undo.last().map(|e| e.origin)
    }

    /// Origin of the entry that `redo` would restore, `None` if nothing.
    pub fn origin_of_redo(&self) -> Option<Origin> {
        self.redo.last().map(|e| e.origin)
    }

    pub fn graph(&self) -> &Graph {
        &self.graph
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.group.as_ref().is_some_and(|g| !g.is_empty())
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Applies a command and records it. In an open group, successive
    /// `SetParam`/`MoveNode` commands on the same node (and parameter) merge.
    pub fn apply(&mut self, cmd: Command) -> Result<Applied, GraphError> {
        self.record(cmd, None)
    }

    /// Like `apply`, with a grouping key: successive commands with the same key form a
    /// single history entry (until any other action).
    pub fn apply_with_key(&mut self, cmd: Command, key: &str) -> Result<Applied, GraphError> {
        self.record(cmd, Some(GestureKey::Custom(key.to_string())))
    }

    /// Atomic batch as a single history entry (used by the MCP).
    pub fn apply_batch(&mut self, cmds: Vec<Command>) -> Result<Applied, GraphError> {
        self.apply(Command::Batch(cmds))
    }

    /// Opens a transaction: everything that follows until `end_group` is undone at once.
    pub fn begin_group(&mut self) {
        if self.group.is_none() {
            self.merge_open = false;
            self.group = Some(vec![]);
        }
    }

    /// Closes the transaction and stores it as a single history entry.
    pub fn end_group(&mut self) {
        let Some(mut g) = self.group.take() else { return };
        self.merge_open = false;
        match g.len() {
            0 => {}
            1 => {
                let mut e = g.remove(0);
                e.key = None;
                self.undo.push(e);
            }
            _ => {
                let forward = Command::Batch(g.iter().map(|e| e.forward.clone()).collect());
                let inverse = Command::Batch(g.iter().rev().map(|e| e.inverse.clone()).collect());
                let origin = g.iter().map(|e| e.origin).reduce(Origin::merge).unwrap_or_default();
                self.undo.push(Entry { forward, inverse, key: None, origin });
            }
        }
    }

    pub fn undo(&mut self) -> Result<Option<Applied>, GraphError> {
        self.end_group();
        // Merging only applies with the previous command: after an undo, no more merging.
        self.merge_open = false;
        let Some(e) = self.undo.pop() else { return Ok(None) };
        match self.graph.apply(e.inverse.clone()) {
            Ok(a) => {
                self.redo.push(e);
                Ok(Some(a))
            }
            Err(err) => {
                self.undo.push(e);
                Err(err)
            }
        }
    }

    pub fn redo(&mut self) -> Result<Option<Applied>, GraphError> {
        self.end_group();
        self.merge_open = false;
        let Some(e) = self.redo.pop() else { return Ok(None) };
        match self.graph.apply(e.forward.clone()) {
            Ok(a) => {
                self.undo.push(Entry { key: None, ..e });
                Ok(Some(a))
            }
            Err(err) => {
                self.redo.push(e);
                Err(err)
            }
        }
    }

    fn record(&mut self, cmd: Command, explicit: Option<GestureKey>) -> Result<Applied, GraphError> {
        // Empty batch (nothing to arrange, nothing to paste): no undo entry, and redo is kept.
        let empty = matches!(&cmd, Command::Batch(v) if v.is_empty());
        let a = self.graph.apply(cmd)?;
        if empty {
            return Ok(a);
        }
        self.redo.clear();
        let key = explicit.or_else(|| if self.group.is_some() { auto_key(&a.forward) } else { None });
        let origin_now = self.origin;
        let entry = Entry { forward: a.forward.clone(), inverse: a.inverse.clone(), key: key.clone(), origin: origin_now };
        if let Some(g) = &mut self.group {
            match g.last_mut() {
                Some(d) if key.is_some() && d.key == key => {
                    d.forward = entry.forward;
                    d.origin = d.origin.merge(origin_now);
                }
                _ => g.push(entry),
            }
        } else {
            match self.undo.last_mut() {
                Some(d) if self.merge_open && key.is_some() && d.key == key => {
                    d.forward = entry.forward;
                    d.origin = d.origin.merge(origin_now);
                }
                _ => self.undo.push(entry),
            }
            self.merge_open = key.is_some();
        }
        Ok(a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_node(h: &mut History) {
        h.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap();
    }

    #[test]
    fn empty_batch_creates_no_undo_entry() {
        let mut h = History::new(Graph::default());
        h.apply_batch(vec![]).unwrap();
        assert!(!h.can_undo(), "un lot vide n'a rien à annuler");
        h.begin_group();
        h.apply_batch(vec![]).unwrap();
        h.end_group();
        assert!(!h.can_undo(), "un groupe ne contenant qu'un lot vide ne crée pas d'entrée");
    }

    #[test]
    fn empty_batch_keeps_redo_and_leaves_previous_undo_alone() {
        let mut h = History::new(Graph::default());
        add_node(&mut h);
        h.undo().unwrap();
        assert!(h.can_redo());
        h.apply_batch(vec![]).unwrap();
        assert!(h.can_redo(), "un lot vide ne vide pas le refaire");
        assert!(!h.can_undo());
        add_node(&mut h);
        h.undo().unwrap();
        assert!(!h.can_undo(), "l'annulation précédente n'est pas touchée par le lot vide");
    }
}
