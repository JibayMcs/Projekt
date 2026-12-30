//! Copy, cut, paste, duplicate: the logic, without any window.
//!
//! The system clipboard content is JSON ([`Clipboard`]): the copied nodes with their
//! parameters and bindings, and the links between them. Pasting builds ONE batch of commands
//! (`RestoreNode` with new ids, `Connect`, `BindParam`): a single history entry, undone in
//! one step. The graph is never modified here.

use std::collections::BTreeMap;

use projekt_graph::{Command, Graph, Link, Node, NodeId, PortRef, component};
use serde::{Deserialize, Serialize};

/// Format marker, to recognise our JSON among any copied text.
const MARKER: &str = "projekt.nodes";

/// Copied nodes and internal links.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clipboard {
    format: String,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
}

impl Clipboard {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("clipboard is serializable")
    }

    /// Reads clipboard text; `None` if it is not Projekt content.
    pub fn from_json(text: &str) -> Option<Clipboard> {
        let t = text.trim_start();
        if !t.starts_with('{') {
            return None;
        }
        let p: Clipboard = serde_json::from_str(t).ok()?;
        (p.format == MARKER && !p.nodes.is_empty()).then_some(p)
    }

    /// Copied first-level nodes (those whose component is not copied with them).
    fn first_level(&self) -> impl Iterator<Item = &Node> {
        self.nodes.iter().filter(|n| n.parent.is_none_or(|p| !self.nodes.iter().any(|x| x.id == p)))
    }

    /// Top-left corner of all the copied nodes (first level only: the content of a copied
    /// component has its own frame of reference).
    pub fn corner(&self) -> [f32; 2] {
        let mut m = [f32::MAX, f32::MAX];
        for n in self.first_level() {
            m[0] = m[0].min(n.position[0]);
            m[1] = m[1].min(n.position[1]);
        }
        m
    }
}

/// Copies the given nodes (missing ones are ignored), the content of the copied components,
/// and the links between them.
pub fn copy(g: &Graph, ids: &[NodeId]) -> Option<Clipboard> {
    let nodes: Vec<Node> = g
        .nodes()
        .filter(|n| ids.contains(&n.id) || ids.iter().any(|c| g.is_descendant(n.id, *c)))
        .cloned()
        .collect();
    if nodes.is_empty() {
        return None;
    }
    let links = g
        .links()
        .filter(|l| nodes.iter().any(|n| n.id == l.from.node) && nodes.iter().any(|n| n.id == l.to.node))
        .cloned()
        .collect();
    Some(Clipboard { format: MARKER.into(), nodes, links })
}

/// Like [`command_paste_in`], at the project root.
pub fn command_paste(g: &Graph, clipboard: &Clipboard, anchor: [f32; 2]) -> Option<(Command, Vec<NodeId>)> {
    command_paste_in(g, clipboard, anchor, None)
}

/// Batch that pastes the copy with new ids into the component `level` (root if `None`), its
/// top-left corner at `anchor`. Also returns the created first-level ids (in the order of the
/// copied nodes).
///
/// Parameter bindings to a copied node are redirected to its copy; those to a node left
/// outside are kept if that node still exists in `g` at the same level, and dropped
/// otherwise. An expression follows the same way, but is kept in any case, and a cited name can
/// find a node of the destination (see [`Graph::pasted_source`]). A pasted component input or output gets a free name; at the root, it is
/// ignored (with its links).
pub fn command_paste_in(g: &Graph, clipboard: &Clipboard, anchor: [f32; 2], level: Option<NodeId>) -> Option<(Command, Vec<NodeId>)> {
    if clipboard.nodes.is_empty() || !anchor.iter().all(|c| c.is_finite()) {
        return None;
    }
    let first: Vec<NodeId> = clipboard.first_level().map(|n| n.id).collect();
    let ignored: Vec<NodeId> = clipboard
        .nodes
        .iter()
        .filter(|n| level.is_none() && first.contains(&n.id) && component::is_port_kind(&n.kind))
        .map(|n| n.id)
        .collect();
    let kept: Vec<&Node> = clipboard.nodes.iter().filter(|n| !ignored.contains(&n.id)).collect();
    if kept.is_empty() {
        return None;
    }
    let start = g.next_node_id().0;
    let new: BTreeMap<NodeId, NodeId> = kept.iter().enumerate().map(|(i, n)| (n.id, NodeId(start + i as u64))).collect();
    let corner = clipboard.corner();
    // Components before their content.
    let depth = |n: &Node| {
        let (mut p, mut current) = (0, n.parent);
        while let Some(c) = current.filter(|c| new.contains_key(c)) {
            p += 1;
            current = clipboard.nodes.iter().find(|x| x.id == c).and_then(|x| x.parent);
            if p > clipboard.nodes.len() {
                break;
            }
        }
        p
    };
    let mut ordered = kept.clone();
    ordered.sort_by_key(|n| depth(n));
    let mut port_names: Vec<(String, String)> = vec![];
    let mut cmds = vec![];
    let mut bindings = vec![];
    for n in ordered {
        let id = new[&n.id];
        let mut copy = n.clone();
        copy.id = id;
        if first.contains(&n.id) {
            copy.parent = level;
            copy.position = [n.position[0] - corner[0] + anchor[0], n.position[1] - corner[1] + anchor[1]];
            if component::is_port_kind(&n.kind) {
                let mut name = g.free_port_name(level, &n.kind, &n.name);
                while port_names.contains(&(n.kind.clone(), name.clone())) {
                    name.push('_');
                }
                port_names.push((n.kind.clone(), name.clone()));
                copy.name = name;
            }
        } else {
            copy.parent = n.parent.and_then(|p| new.get(&p).copied());
        }
        // A parameter that designates a node (feedback) follows the copy when its target is copied.
        component::remap_references(&mut copy, &new);
        for e in copy.exposed.values_mut() {
            if let Some(nv) = new.get(&e.node) {
                e.node = *nv;
            }
        }
        for (param, mut l) in std::mem::take(&mut copy.bindings) {
            if let Some(nv) = new.get(&l.source) {
                l.source = *nv;
            } else if g.node(l.source).is_none_or(|s| s.parent != copy.parent) {
                continue;
            }
            bindings.push(Command::BindParam { node: id, param, binding: l });
        }
        // Expressions are always kept: a cited node that is nowhere is reported on the parameter.
        for (param, mut e) in std::mem::take(&mut copy.expressions) {
            e.remap(|source, cited| match source.and_then(|s| new.get(&s)) {
                Some(copied) => Some(*copied),
                None if first.contains(&n.id) => g.pasted_source(level, source, cited),
                None => None,
            });
            bindings.push(Command::SetExpression { node: id, param, expression: e });
        }
        cmds.push(Command::RestoreNode { node: copy, links: vec![] });
    }
    for l in &clipboard.links {
        let (Some(of), Some(to)) = (new.get(&l.from.node), new.get(&l.to.node)) else { continue };
        cmds.push(Command::Connect { from: (*of, l.from.port.clone()), to: (*to, l.to.port.clone()) });
    }
    cmds.extend(bindings);
    let created = first.iter().filter_map(|p| new.get(p).copied()).collect();
    Some((Command::Batch(cmds), created))
}

/// Duplicates nodes in place, shifted by `offset` (copy + paste without the clipboard).
pub fn command_duplicate(g: &Graph, ids: &[NodeId], offset: [f32; 2]) -> Option<(Command, Vec<NodeId>)> {
    let clipboard = copy(g, ids)?;
    let corner = clipboard.corner();
    let level = ids.first().and_then(|n| g.parent_of(*n));
    command_paste_in(g, &clipboard, [corner[0] + offset[0], corner[1] + offset[1]], level)
}

/// Builds a `Link` from two endpoints (helper for tests and insertion).
pub fn link(of: (NodeId, &str), to: (NodeId, &str)) -> Link {
    Link {
        from: PortRef { node: of.0, port: of.1.into() },
        to: PortRef { node: to.0, port: to.1.into() },
    }
}

#[cfg(test)]
mod tests {
    use projekt_graph::{History, Binding, ParamValue};

    use super::*;
    use crate::sync::{apply, command_connect};

    fn add(h: &mut History, kind: &str, x: f32) -> NodeId {
        apply(h, Command::AddNode { kind: kind.into(), position: [x, 5.0], name: None }, None).unwrap().unwrap()
    }
    fn connect(h: &mut History, of: (NodeId, &str), to: (NodeId, &str)) {
        let c = command_connect(h.graph(), of, to);
        apply(h, c, None).unwrap();
    }

    /// noise -> mix.a, noise2 -> mix.b; mix -> output.
    fn example() -> (History, [NodeId; 4]) {
        let mut h = History::new(Graph::new());
        let b1 = add(&mut h, "texture.noise", 0.0);
        let b2 = add(&mut h, "texture.noise", 100.0);
        let m = add(&mut h, "texture.mix", 300.0);
        let s = add(&mut h, "output.screen", 500.0);
        connect(&mut h, (b1, "output"), (m, "a"));
        connect(&mut h, (b2, "output"), (m, "b"));
        connect(&mut h, (m, "output"), (s, "input"));
        (h, [b1, b2, m, s])
    }

    #[test]
    fn paste_is_a_single_undo_step_with_new_ids() {
        let (mut h, [b1, b2, m, _s]) = example();
        let clipboard = copy(h.graph(), &[b1, b2, m]).unwrap();
        assert_eq!(clipboard.nodes.len(), 3);
        // Only the two internal links are kept (not mix -> output).
        assert_eq!(clipboard.links.len(), 2);
        let (cmd, created) = command_paste(h.graph(), &clipboard, [1000.0, 200.0]).unwrap();
        let revision = h.graph().revision();
        apply(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().revision(), revision + 1);
        assert_eq!(created.len(), 3);
        assert!(created.iter().all(|c| ![b1, b2, m].contains(c)));
        assert_eq!(h.graph().nodes().count(), 7);
        assert_eq!(h.graph().links().count(), 5);
        // The internal links connect the copies to each other.
        let (c1, c2, cm) = (created[0], created[1], created[2]);
        assert!(h.graph().links().any(|l| l.from.node == c1 && l.to.node == cm && l.to.port == "a"));
        assert!(h.graph().links().any(|l| l.from.node == c2 && l.to.node == cm && l.to.port == "b"));
        // The top-left corner of the copies is at the anchor, the relative layout is preserved.
        assert_eq!(h.graph().node(c1).unwrap().position, [1000.0, 200.0]);
        assert_eq!(h.graph().node(cm).unwrap().position, [1300.0, 200.0]);
        // A single undo removes everything; a redo restores the same ids.
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), 4);
        assert_eq!(h.graph().links().count(), 3);
        h.redo().unwrap();
        assert!(h.graph().node(cm).is_some());
        assert_eq!(h.graph().links().count(), 5);
    }

    #[test]
    fn json_round_trips_and_rejects_anything_else() {
        let (h, [b1, _, m, _]) = example();
        let clipboard = copy(h.graph(), &[b1, m]).unwrap();
        let json = clipboard.to_json();
        assert_eq!(Clipboard::from_json(&json).unwrap(), clipboard);
        assert!(Clipboard::from_json("hello").is_none());
        assert!(Clipboard::from_json("{\"a\": 1}").is_none());
        assert!(Clipboard::from_json("").is_none());
    }

    #[test]
    fn pasting_into_another_graph_keeps_the_parameters() {
        let (mut h, [b1, ..]) = example();
        apply(&mut h, Command::SetParam { node: b1, param: "scale".into(), value: ParamValue::Float(9.0) }, None).unwrap();
        let json = copy(h.graph(), &[b1]).unwrap().to_json();
        let mut other = History::new(Graph::new());
        let clipboard = Clipboard::from_json(&json).unwrap();
        let (cmd, created) = command_paste(other.graph(), &clipboard, [0.0, 0.0]).unwrap();
        apply(&mut other, cmd, None).unwrap();
        assert_eq!(created, vec![NodeId(1)]);
        assert_eq!(other.graph().node(NodeId(1)).unwrap().params["scale"], ParamValue::Float(9.0));
    }

    #[test]
    fn duplicate_shifts_and_keeps_the_bindings() {
        let mut h = History::new(Graph::new());
        let c = add(&mut h, "channels.constant", 0.0);
        let b = add(&mut h, "texture.noise", 200.0);
        let binding = Binding::new(c, "a");
        // The channel name is only checked at evaluation.
        apply(&mut h, Command::BindParam { node: b, param: "scale".into(), binding }, None).unwrap();

        // Both copied: the noise copy reads the constant copy.
        let (cmd, created) = command_duplicate(h.graph(), &[c, b], [40.0, 40.0]).unwrap();
        apply(&mut h, cmd, None).unwrap();
        let (c2, b2) = (created[0], created[1]);
        assert_eq!(h.graph().node(b2).unwrap().bindings["scale"].source, c2);
        assert_eq!(h.graph().node(c2).unwrap().position, [40.0, 45.0]);

        // Noise alone: its copy stays bound to the original constant, which still exists.
        let (cmd, created) = command_duplicate(h.graph(), &[b], [0.0, 60.0]).unwrap();
        apply(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().node(created[0]).unwrap().bindings["scale"].source, c);
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), 4);
    }

    #[test]
    fn expressions_follow_the_copies() {
        let mut h = History::new(Graph::new());
        let lfo = add(&mut h, "value.lfo", 0.0);
        apply(&mut h, Command::RenameNode { node: lfo, name: "LFO".into() }, None).unwrap();
        let noise = add(&mut h, "texture.noise", 200.0);
        let expression = h.graph().parse_expression(noise, "scale", "ch(\"LFO\", \"value\")").unwrap();
        apply(&mut h, Command::SetExpression { node: noise, param: "scale".into(), expression }, None).unwrap();
        let source = |h: &History, n: NodeId| h.graph().node(n).unwrap().expressions["scale"].sources[0];

        // Both copied: the copy reads the copied LFO, although both have the same name.
        let (cmd, created) = command_duplicate(h.graph(), &[lfo, noise], [40.0, 40.0]).unwrap();
        apply(&mut h, cmd, None).unwrap();
        assert_eq!(source(&h, created[1]), Some(created[0]));
        // The noise alone: its copy reads the original.
        let (cmd, created) = command_duplicate(h.graph(), &[noise], [0.0, 60.0]).unwrap();
        apply(&mut h, cmd, None).unwrap();
        assert_eq!(source(&h, created[0]), Some(lfo));

        // In another project, where the id is another node: found by name, or left without source.
        let clipboard = copy(h.graph(), &[noise]).unwrap();
        let mut other = History::new(Graph::new());
        assert_eq!(add(&mut other, "value.lfo", 0.0), lfo);
        apply(&mut other, Command::RenameNode { node: lfo, name: "Other".into() }, None).unwrap();
        let (cmd, created) = command_paste(other.graph(), &clipboard, [0.0, 0.0]).unwrap();
        apply(&mut other, cmd, None).unwrap();
        assert_eq!(source(&other, created[0]), None);
        assert_eq!(other.graph().node(created[0]).unwrap().expressions["scale"].text, "ch(\"LFO\", \"value\")");
        let named = add(&mut other, "value.lfo", 0.0);
        apply(&mut other, Command::RenameNode { node: named, name: "LFO".into() }, None).unwrap();
        let (cmd, created) = command_paste(other.graph(), &clipboard, [0.0, 0.0]).unwrap();
        apply(&mut other, cmd, None).unwrap();
        assert_eq!(source(&other, created[0]), Some(named));
    }

    #[test]
    fn copying_a_component_takes_its_content_and_pasting_into_a_component() {
        let (mut h, [b1, b2, m, s]) = example();
        let comp = apply(&mut h, Command::Group { nodes: vec![b2, m], name: None }, None).unwrap().unwrap();
        let clipboard = copy(h.graph(), &[comp]).unwrap();
        // The component, its content (noise, mix) and its ports (one input, one output).
        assert_eq!(clipboard.nodes.len(), 5);
        let (cmd, created) = command_paste(h.graph(), &clipboard, [0.0, 800.0]).unwrap();
        apply(&mut h, cmd, None).unwrap();
        assert_eq!(created.len(), 1);
        let copied = created[0];
        let g = h.graph();
        assert!(g.is_component(copied));
        assert_eq!(g.node(copied).unwrap().position, [0.0, 800.0]);
        assert_eq!(g.inputs_of(copied), g.inputs_of(comp));
        assert_eq!(g.children(Some(copied)).count(), 4);
        // Wired like the original, the copy feeds the output through its own mix.
        let input = g.inputs_of(copied)[0].name.clone();
        apply(&mut h, Command::Connect { from: (b1, "output".into()), to: (copied, input) }, None).unwrap();
        let c = command_connect(h.graph(), (copied, "output"), (s, "input"));
        apply(&mut h, c, None).unwrap();
        let mix2 = h.graph().children(Some(copied)).find(|n| n.kind == "texture.mix").unwrap().id;
        assert_eq!(h.graph().effective_inputs(s)["input"], mix2);
        // Pasting a root node into the component: it is created there.
        let clipboard = copy(h.graph(), &[b1]).unwrap();
        let (cmd, created) = command_paste_in(h.graph(), &clipboard, [0.0, 0.0], Some(comp)).unwrap();
        apply(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().parent_of(created[0]), Some(comp));
        // Duplicating a port inside its component: free name.
        let port = h.graph().component_port(comp, "output", false).unwrap();
        let (cmd, created) = command_duplicate(h.graph(), &[port], [0.0, 50.0]).unwrap();
        apply(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().node(created[0]).unwrap().name, "output2");
    }

    #[test]
    fn nothing_to_copy_or_paste() {
        let (h, _) = example();
        assert!(copy(h.graph(), &[]).is_none());
        assert!(copy(h.graph(), &[NodeId(999)]).is_none());
        let clipboard = copy(h.graph(), &[NodeId(1)]).unwrap();
        assert!(command_paste(h.graph(), &clipboard, [f32::NAN, 0.0]).is_none());
    }
}
