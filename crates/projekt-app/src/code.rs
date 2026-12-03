//! Buffer of a code window (see `code_window`): typing is committed to the graph (hence
//! recompiled by the engine) after a short pause in typing, as a single history entry. Each
//! window owns one buffer, bound to its node; the buffer follows the graph when no typing is
//! pending (undo, reload).

use std::time::{Duration, Instant};

use projekt_graph::{Command, History, NodeId, ParamValue};

use crate::sync::apply;

/// Pause in typing before the on-the-fly recompilation.
pub const DELAY: Duration = Duration::from_millis(350);

#[derive(Default)]
pub struct CodeBuffer {
    node: Option<NodeId>,
    pub text: String,
    last_edit: Option<Instant>,
}

impl CodeBuffer {
    /// True if changes are still waiting to be sent to the graph.
    pub fn pending(&self) -> bool {
        self.last_edit.is_some()
    }

    fn graph_code(h: &History, n: NodeId) -> String {
        match h.graph().node(n).and_then(|x| x.params.get("code")) {
            Some(ParamValue::Text(t)) => t.clone(),
            _ => String::new(),
        }
    }

    /// Call every frame before showing the editor: tracks the node and the graph.
    pub fn sync(&mut self, h: &mut History, n: NodeId, now: Instant) {
        if self.node != Some(n) {
            self.send(h, now, true);
            self.node = Some(n);
            self.text = Self::graph_code(h, n);
            self.last_edit = None;
        } else if self.last_edit.is_none() {
            // No typing in progress: the graph is authoritative (undo, reload).
            let g = Self::graph_code(h, n);
            if g != self.text {
                self.text = g;
            }
        }
    }

    /// Records a keystroke.
    pub fn modified(&mut self, now: Instant) {
        self.last_edit = Some(now);
    }

    /// Sends the code to the graph if the delay has elapsed (or `force`). Returns any error.
    pub fn send(&mut self, h: &mut History, now: Instant, force: bool) -> Option<String> {
        let (Some(n), Some(t)) = (self.node, self.last_edit) else { return None };
        if !force && now.duration_since(t) < DELAY {
            return None;
        }
        self.last_edit = None;
        if h.graph().node(n).is_none() || Self::graph_code(h, n) == self.text {
            return None;
        }
        apply(h, Command::SetParam { node: n, param: "code".into(), value: ParamValue::Text(self.text.clone()) }, None)
            .err()
    }

    /// Time remaining before sending, to schedule the next repaint.
    pub fn remains(&self, now: Instant) -> Option<Duration> {
        self.last_edit.map(|t| DELAY.saturating_sub(now.duration_since(t)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::Graph;

    #[test]
    fn typing_is_sent_after_the_delay_as_one_entry() {
        let mut h = History::new(Graph::new());
        let n = apply(&mut h, Command::AddNode { kind: "texture.shader".into(), position: [0.0; 2], name: None }, None)
            .unwrap()
            .unwrap();
        let before = CodeBuffer::graph_code(&h, n);
        let t0 = Instant::now();
        let mut b = CodeBuffer::default();
        b.sync(&mut h, n, t0);
        assert_eq!(b.text, before);
        b.text.push_str("// a");
        b.modified(t0);
        b.text.push_str("b");
        b.modified(t0 + Duration::from_millis(100));
        // Too early: nothing is sent.
        assert!(b.send(&mut h, t0 + Duration::from_millis(200), false).is_none());
        assert_eq!(CodeBuffer::graph_code(&h, n), before);
        // Delay elapsed since the last keystroke.
        b.send(&mut h, t0 + Duration::from_millis(600), false);
        assert_eq!(CodeBuffer::graph_code(&h, n), format!("{before}// ab"));
        assert!(!b.pending());
        h.undo().unwrap();
        assert_eq!(CodeBuffer::graph_code(&h, n), before);
        b.sync(&mut h, n, t0);
        assert_eq!(b.text, before);
    }
}
