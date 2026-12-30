//! Synchronization between the projekt-graph graph and the egui-snarl editor.
//!
//! Graph to editor direction: [`Mirror::reconcile`] makes the `Snarl` match the graph
//! (nodes, positions, links). Editor to graph direction: the editor never modifies the
//! graph, it builds [`Command`]s (functions of this module) which it applies through the
//! [`History`], exactly as the MCP does. No dependency on a window.

use std::collections::{BTreeSet, HashMap};

use egui::pos2;
use egui_snarl::{InPinId, NodeId as SNode, OutPinId, Snarl};
use projekt_graph::{Command, CommentId, Comment, CommentKind, Graph, History, Link, Node, NodeId, ParamValue};

/// Position gap (in graph units) below which no `MoveNode` is generated.
const THRESHOLD_MOVE: f32 = 0.01;

/// Ratio between the editor's internal coordinate space (egui-snarl) and the graph's. The editor
/// draws in "crisp text" mode (`crisp_magnified_text`): style and nodes are set to this
/// scale (the maximum zoom), then the scene is scaled down. Editor node positions are thus
/// `SCALE_EDITOR` times those of the graph; the view exposed to the application
/// (`View::transform`) absorbs this factor: it goes from graph space to the screen.
pub const SCALE_EDITOR: f32 = 3.0;

/// Position of a graph node in the editor's coordinate space.
fn to_editor(p: [f32; 2]) -> egui::Pos2 {
    pos2(p[0] * SCALE_EDITOR, p[1] * SCALE_EDITOR)
}

/// The displayed `Snarl` and the id mapping.
#[derive(Default)]
pub struct Mirror {
    pub snarl: Snarl<NodeId>,
    ids: HashMap<NodeId, SNode>,
    revision: Option<u64>,
    /// Graph identifier (project change): forces a rebuild.
    pub generation: u64,
    generation_view: u64,
    /// Displayed component (`None`: the project root). Only its nodes are in the Snarl.
    level: Option<NodeId>,
}

impl Mirror {
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests a full rebuild on the next pass (new project opened).
    pub fn reset(&mut self) {
        self.generation += 1;
    }

    /// Displayed component (`None`: root).
    pub fn level(&self) -> Option<NodeId> {
        self.level
    }

    /// Displays component `level` (`None`: the root): rebuild on the next pass.
    pub fn set_level(&mut self, level: Option<NodeId>) {
        if self.level != level {
            self.level = level;
            self.generation += 1;
        }
    }

    pub fn snarl_id(&self, n: NodeId) -> Option<SNode> {
        self.ids.get(&n).copied()
    }

    /// Makes the Snarl match the graph. No effect if the revision has not changed.
    pub fn reconcile(&mut self, graph: &Graph) {
        if self.generation != self.generation_view {
            self.snarl = Snarl::new();
            self.ids.clear();
            self.revision = None;
            self.generation_view = self.generation;
        }
        if self.revision == Some(graph.revision()) {
            return;
        }
        self.revision = Some(graph.revision());
        // Displayed component gone (undo, deletion): back to the root.
        if let Some(c) = self.level
            && !graph.is_component(c)
        {
            self.level = None;
            self.snarl = Snarl::new();
            self.ids.clear();
        }
        let level = self.level;

        let to_remove: Vec<NodeId> =
            self.ids.keys().filter(|n| graph.node(**n).is_none_or(|x| x.parent != level)).copied().collect();
        for n in to_remove {
            if let Some(s) = self.ids.remove(&n) {
                self.snarl.remove_node(s);
            }
        }
        for n in graph.children(level) {
            let pos = to_editor(n.position);
            match self.ids.get(&n.id) {
                Some(s) => {
                    if let Some(info) = self.snarl.get_node_info_mut(*s)
                        && (info.pos - pos).abs().max_elem() > THRESHOLD_MOVE * SCALE_EDITOR
                    {
                        info.pos = pos;
                    }
                }
                None => {
                    let s = self.snarl.insert_node(pos, n.id);
                    self.ids.insert(n.id, s);
                }
            }
        }

        sync_wires(graph, &mut self.snarl, &self.ids);
    }

    /// Nodes whose position in the editor differs from the graph's (drag in progress).
    pub fn moves(&self, graph: &Graph) -> Vec<(NodeId, [f32; 2])> {
        self.ids
            .iter()
            .filter_map(|(n, s)| {
                let info = self.snarl.get_node_info(*s)?;
                let g = graph.node(*n)?;
                let new = [info.pos.x / SCALE_EDITOR, info.pos.y / SCALE_EDITOR];
                let gap = (new[0] - g.position[0]).abs().max((new[1] - g.position[1]).abs());
                (gap > THRESHOLD_MOVE && new.iter().all(|c| c.is_finite())).then_some((*n, new))
            })
            .collect()
    }
}

pub fn index_output(g: &Graph, n: NodeId, port: &str) -> Option<usize> {
    g.outputs_of(n).iter().position(|p| p.name == port)
}

pub fn index_input(g: &Graph, n: NodeId, port: &str) -> Option<usize> {
    g.inputs_of(n).iter().position(|p| p.name == port)
}

pub fn name_output(g: &Graph, n: NodeId, index: usize) -> Option<String> {
    g.outputs_of(n).get(index).map(|p| p.name.clone())
}

pub fn name_input(g: &Graph, n: NodeId, index: usize) -> Option<String> {
    g.inputs_of(n).get(index).map(|p| p.name.clone())
}

/// Editor node of each displayed graph node.
pub fn snarl_ids(snarl: &Snarl<NodeId>) -> HashMap<NodeId, SNode> {
    snarl.node_ids().map(|(s, n)| (*n, s)).collect()
}

/// Editor wire of a graph link, if both its nodes are displayed.
fn wire_of(g: &Graph, ids: &HashMap<NodeId, SNode>, l: &Link) -> Option<(OutPinId, InPinId)> {
    let from = ids.get(&l.from.node)?;
    let to = ids.get(&l.to.node)?;
    let output = index_output(g, l.from.node, &l.from.port)?;
    let input = index_input(g, l.to.node, &l.to.port)?;
    Some((OutPinId { node: *from, output }, InPinId { node: *to, input }))
}

/// Makes the editor wires match the graph links. The editor removes wires by itself during some
/// gestures (see [`command_dropped`]), so this is called every frame the graph may have
/// diverged from the editor, not only when the graph revision changes.
pub fn sync_wires(g: &Graph, snarl: &mut Snarl<NodeId>, ids: &HashMap<NodeId, SNode>) {
    let wanted: BTreeSet<(OutPinId, InPinId)> = g.links().filter_map(|l| wire_of(g, ids, l)).collect();
    let shown: BTreeSet<(OutPinId, InPinId)> = snarl.wires().collect();
    for (o, i) in shown.difference(&wanted).copied().collect::<Vec<_>>() {
        snarl.disconnect(o, i);
    }
    for (o, i) in wanted.difference(&shown).copied().collect::<Vec<_>>() {
        snarl.connect(o, i);
    }
}

/// Command deleting the graph links whose wire the editor dropped by itself during a gesture.
/// While a pin is dragged with a modifier, egui-snarl removes its wires before the drop is known.
/// On a drop, the links touching `outs` or `ins` that the editor no longer shows are the ones
/// the user removed: they are deleted from the graph as a single batch. `None` if there are none.
pub fn command_dropped(g: &Graph, snarl: &Snarl<NodeId>, outs: &[OutPinId], ins: &[InPinId]) -> Option<Command> {
    let ids = snarl_ids(snarl);
    let shown: BTreeSet<(OutPinId, InPinId)> = snarl.wires().collect();
    let from: Vec<(NodeId, String)> = outs
        .iter()
        .filter_map(|p| {
            let n = *snarl.get_node(p.node)?;
            Some((n, name_output(g, n, p.output)?))
        })
        .collect();
    let to: Vec<(NodeId, String)> = ins
        .iter()
        .filter_map(|p| {
            let n = *snarl.get_node(p.node)?;
            Some((n, name_input(g, n, p.input)?))
        })
        .collect();
    let cmds: Vec<Command> = g
        .links()
        .filter(|l| {
            from.iter().any(|(n, port)| l.from.node == *n && l.from.port == *port)
                || to.iter().any(|(n, port)| l.to.node == *n && l.to.port == *port)
        })
        .filter(|l| wire_of(g, &ids, l).is_some_and(|w| !shown.contains(&w)))
        .map(command_unlink)
        .collect();
    (!cmds.is_empty()).then_some(Command::Batch(cmds))
}

// ---------------------------------------------------------------------------
// Editor to commands
// ---------------------------------------------------------------------------

/// Link from an output to an input: replaces the input's existing link, if any.
pub fn command_connect(g: &Graph, of: (NodeId, &str), to: (NodeId, &str)) -> Command {
    let from = (of.0, of.1.to_string());
    let to = (to.0, to.1.to_string());
    let existing: Option<&Link> = g.links().find(|l| l.to.node == to.0 && l.to.port == to.1);
    match existing {
        Some(l) if l.from.node == of.0 && l.from.port == of.1 => Command::Batch(vec![]),
        Some(l) => Command::Batch(vec![
            Command::Disconnect { from: (l.from.node, l.from.port.clone()), to: to.clone() },
            Command::Connect { from, to },
        ]),
        None => Command::Connect { from, to },
    }
}

/// Whole command of a wire released from pin `from` onto pin `to`, wires picked up by the
/// gesture included (see [`command_dropped`]). Both parts are planned on the same graph: a link
/// is disconnected once even if it was both picked up and replaced, and a wire put back where it
/// was is left alone. `None` if a pin matches no port.
pub fn command_rewire(g: &Graph, snarl: &Snarl<NodeId>, from: OutPinId, to: InPinId) -> Option<Command> {
    let (a, b) = (*snarl.get_node(from.node)?, *snarl.get_node(to.node)?);
    let (po, pi) = (name_output(g, a, from.output)?, name_input(g, b, to.input)?);
    let kept = Command::Disconnect { from: (a, po.clone()), to: (b, pi.clone()) };
    let mut cmds = match command_dropped(g, snarl, &[from], &[to]) {
        Some(Command::Batch(v)) => v,
        other => other.into_iter().collect(),
    };
    cmds.retain(|c| *c != kept);
    // Ports of different types: the default converter is inserted between the two nodes.
    let connection = match (crate::convert::output_type(g, a, &po), crate::convert::input_type(g, b, &pi)) {
        (Some(tf), Some(tt)) if tf != tt => {
            let (convert, _) = crate::convert::command_convert(g, (a, &po), (b, &pi), crate::convert::middle(g, a, b))?;
            convert
        }
        _ => command_connect(g, (a, &po), (b, &pi)),
    };
    match connection {
        Command::Batch(v) => {
            for c in v {
                if !cmds.contains(&c) {
                    cmds.push(c);
                }
            }
        }
        c => cmds.push(c),
    }
    Some(Command::Batch(cmds))
}

/// Releases a wire from pin `from` onto pin `to` (see [`command_rewire`]). Once applied, the
/// wire is shown in the editor right away: several picked-up wires are connected one by one in
/// the same frame, and the next ones must not take this one for deleted.
pub fn rewire(h: &mut History, snarl: &mut Snarl<NodeId>, from: OutPinId, to: InPinId) -> Result<(), String> {
    let g = h.graph();
    if let (Some(&a), Some(&b)) = (snarl.get_node(from.node), snarl.get_node(to.node))
        && let (Some(po), Some(pi)) = (name_output(g, a, from.output), name_input(g, b, to.input))
        && let (Some(tf), Some(tt)) = (crate::convert::output_type(g, a, &po), crate::convert::input_type(g, b, &pi))
        && !crate::convert::accepts(tf, tt)
    {
        return Err(crate::convert::refusal(tf, tt));
    }
    let Some(cmd) = command_rewire(h.graph(), snarl, from, to) else { return Ok(()) };
    let converted = matches!(&cmd, Command::Batch(v) if v.iter().any(|c| matches!(c, Command::RestoreNode { .. })));
    apply(h, cmd, None)?;
    // A converter node is not in the editor yet: the next reconcile draws it and its two wires.
    if !converted {
        snarl.connect(from, to);
    }
    Ok(())
}

pub fn command_unlink(l: &Link) -> Command {
    Command::Disconnect { from: (l.from.node, l.from.port.clone()), to: (l.to.node, l.to.port.clone()) }
}

/// Removes all links arriving at an input.
pub fn command_clear_input(g: &Graph, n: NodeId, port: &str) -> Command {
    Command::Batch(g.links().filter(|l| l.to.node == n && l.to.port == port).map(command_unlink).collect())
}

/// Removes all links leaving an output.
pub fn command_clear_output(g: &Graph, n: NodeId, port: &str) -> Command {
    Command::Batch(g.links().filter(|l| l.from.node == n && l.from.port == port).map(command_unlink).collect())
}

/// Deletes a set of nodes as a single history entry.
pub fn command_delete(nodes: &[NodeId]) -> Command {
    Command::Batch(nodes.iter().map(|n| Command::RemoveNode { node: *n }).collect())
}

/// Applies a command; an empty command leaves no history entry.
/// `gesture` groups the commands of a single continuous gesture (slider, drag) into one entry.
pub fn apply(h: &mut History, cmd: Command, gesture: Option<&str>) -> Result<Option<NodeId>, String> {
    if matches!(&cmd, Command::Batch(v) if v.is_empty()) {
        return Ok(None);
    }
    let r = match gesture {
        Some(k) => h.apply_with_key(cmd, k),
        None => h.apply(cmd),
    };
    r.map(|a| a.created).map_err(|e| e.to_string())
}

/// Commits the node name being typed, if it changed, and ends the typing.
pub fn commit_name(h: &mut History, renaming: &mut Option<(NodeId, String)>) -> Result<(), String> {
    match renaming.take() {
        Some((node, name)) if h.graph().node(node).is_some_and(|n| n.name != name) => {
            apply(h, Command::RenameNode { node, name }, None).map(|_| ())
        }
        _ => Ok(()),
    }
}

/// Sets a parameter (a single history entry per gesture).
pub fn set(h: &mut History, node: NodeId, param: &str, value: ParamValue, gesture: u64) -> Result<(), String> {
    let key = format!("param:{}:{param}:{gesture}", node.0);
    apply(h, Command::SetParam { node, param: param.into(), value }, Some(&key)).map(|_| ())
}

/// Sets a parameter of a node. Changing `cols` or `rows` of a `texture.grid_warp` also resamples
/// its `points` to the new grid, in the same history entry (the alignment already done is kept).
pub fn set_param(h: &mut History, node: NodeId, param: &str, value: ParamValue, gesture: u64) -> Result<(), String> {
    let resampled = match (h.graph().node(node), &value) {
        (Some(n), ParamValue::Int(new)) if n.kind == "texture.grid_warp" && (param == "cols" || param == "rows") => {
            let size = |id: &str| match n.params.get(id) {
                Some(ParamValue::Int(v)) => (*v).max(0) as usize,
                _ => 3,
            };
            let (cols, rows) = (size("cols"), size("rows"));
            let new = (*new).max(0) as usize;
            let (new_cols, new_rows) = if param == "cols" { (new, rows) } else { (cols, new) };
            let points = match n.params.get("points") {
                Some(ParamValue::Points(p)) => p.clone(),
                _ => projekt_graph::regular_grid(cols, rows),
            };
            Some(projekt_graph::resample_grid(&points, cols, rows, new_cols, new_rows))
        }
        _ => None,
    };
    let Some(points) = resampled else { return set(h, node, param, value, gesture) };
    let key = format!("param:{}:{param}:{gesture}", node.0);
    let batch = Command::Batch(vec![
        Command::SetParam { node, param: param.into(), value },
        Command::SetParam { node, param: "points".into(), value: ParamValue::Points(points) },
    ]);
    apply(h, batch, Some(&key)).map(|_| ())
}

/// Carries the moves made in the editor over to the graph: ONE batch per gesture (all nodes
/// moved together form a single history entry). `group` is a selection the editor does not
/// move itself (Ctrl+A): if one of its nodes moves, the others follow by the same offset.
pub fn apply_moves(h: &mut History, mirror: &Mirror, gesture: u64, group: &[NodeId]) -> Result<(), String> {
    let mut moved = mirror.moves(h.graph());
    if let Some((n, pos)) = moved.iter().find(|(n, _)| group.contains(n)).copied() {
        let before = h.graph().node(n).map_or(pos, |x| x.position);
        let (dx, dy) = (pos[0] - before[0], pos[1] - before[1]);
        for m in group {
            if moved.iter().any(|(d, _)| d == m) {
                continue;
            }
            if let Some(x) = h.graph().node(*m) {
                moved.push((*m, [x.position[0] + dx, x.position[1] + dy]));
            }
        }
    }
    let cmds: Vec<Command> = moved.into_iter().map(|(node, position)| Command::MoveNode { node, position }).collect();
    apply(h, Command::Batch(cmds), Some(&format!("move:{gesture}"))).map(|_| ())
}

/// Estimated width and height of a node (graph space), for framing and wrapping.
pub const SIZE_NODE: [f32; 2] = [200.0, 130.0];

/// Rectangle (min, max) containing the given nodes, from their estimated size.
pub fn bbox_nodes(g: &Graph, ids: &[NodeId]) -> Option<([f32; 2], [f32; 2])> {
    let mut bbox: Option<([f32; 2], [f32; 2])> = None;
    for n in ids.iter().filter_map(|i| g.node(*i)) {
        let (a, b) = (n.position, [n.position[0] + SIZE_NODE[0], n.position[1] + SIZE_NODE[1]]);
        bbox = Some(match bbox {
            None => (a, b),
            Some((m, x)) => ([m[0].min(a[0]), m[1].min(a[1])], [x[0].max(b[0]), x[1].max(b[1])]),
        });
    }
    bbox
}

/// Nodes whose position (top-left corner) is inside the frame: those it groups.
pub fn nodes_in_frame(g: &Graph, frame: &Comment) -> Vec<NodeId> {
    g.children(frame.parent)
        .filter(|n| {
            (frame.position[0]..=frame.position[0] + frame.size[0]).contains(&n.position[0])
                && (frame.position[1]..=frame.position[1] + frame.size[1]).contains(&n.position[1])
        })
        .map(|n| n.id)
        .collect()
}

/// Named frame around the given nodes (margin of 30, title banner above).
pub fn command_wrap(g: &Graph, ids: &[NodeId], title: &str) -> Option<Command> {
    let (min, max) = bbox_nodes(g, ids)?;
    let mut c = Comment::new(
        CommentKind::Frame,
        [min[0] - 30.0, min[1] - 60.0],
        [max[0] - min[0] + 60.0, max[1] - min[1] + 90.0],
    );
    c.title = title.into();
    c.parent = ids.first().and_then(|n| g.parent_of(*n));
    Some(Command::AddComment { comment: c })
}

/// Resizes the body of a node by `delta` (graph units, dragged corner), kept between the
/// limits of the model. `None` if the size does not change.
pub fn command_resize(g: &Graph, node: NodeId, delta: [f32; 2]) -> Option<Command> {
    let n = g.node(node)?;
    let current = n.body_size();
    let size = [0, 1].map(|i| (current[i] + delta[i]).clamp(Node::SIZE_MIN[i], Node::SIZE_MAX[i]));
    (size != current && size.iter().all(|c| c.is_finite())).then_some(Command::ResizeNode { node, size: Some(size) })
}

/// One step of a corner drag (see [`command_resize`]): all the steps of the same `gesture` form
/// a single history entry.
pub fn apply_resize(h: &mut History, node: NodeId, delta: [f32; 2], gesture: u64) -> Result<(), String> {
    let Some(cmd) = command_resize(h.graph(), node, delta) else { return Ok(()) };
    apply(h, cmd, Some(&format!("resize:{}:{gesture}", node.0))).map(|_| ())
}

/// Moves a frame by `delta` with the nodes it groups: a single batch.
pub fn command_move_frame(g: &Graph, id: CommentId, nodes: &[NodeId], delta: [f32; 2]) -> Option<Command> {
    let mut c = g.comment(id)?.clone();
    c.position = [c.position[0] + delta[0], c.position[1] + delta[1]];
    let mut cmds = vec![Command::UpdateComment { comment: c }];
    for n in nodes.iter().filter_map(|n| g.node(*n)) {
        cmds.push(Command::MoveNode { node: n.id, position: [n.position[0] + delta[0], n.position[1] + delta[1]] });
    }
    Some(Command::Batch(cmds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(h: &mut History, kind: &str, x: f32) -> NodeId {
        apply(h, Command::AddNode { kind: kind.into(), position: [x, 0.0], name: None }, None).unwrap().unwrap()
    }

    #[test]
    fn grid_warp_size_change_resamples_the_points_in_one_undo() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.grid_warp", 0.0);
        let mut moved = projekt_graph::regular_grid(3, 3);
        moved[4] = [0.7, 0.3];
        set_param(&mut h, n, "points", ParamValue::Points(moved.clone()), 1).unwrap();
        set_param(&mut h, n, "cols", ParamValue::Int(5), 2).unwrap();
        let points = |h: &History| match h.graph().node(n).unwrap().params.get("points") {
            Some(ParamValue::Points(p)) => p.clone(),
            _ => panic!("points"),
        };
        let grown = points(&h);
        assert_eq!(grown.len(), 15);
        // The middle of the 5x3 grid is still the moved point.
        assert!((grown[7][0] - 0.7).abs() < 1e-6 && (grown[7][1] - 0.3).abs() < 1e-6, "{:?}", grown[7]);
        h.undo().unwrap();
        assert_eq!(points(&h), moved);
        assert!(matches!(h.graph().node(n).unwrap().params.get("cols"), None | Some(ParamValue::Int(3))));
    }

    #[test]
    fn mirror_follows_the_graph() {
        let mut h = History::new(Graph::new());
        let b = add(&mut h, "texture.noise", 0.0);
        let m = add(&mut h, "texture.mix", 200.0);
        { let c = command_connect(h.graph(), (b, "output"), (m, "a")); apply(&mut h, c, None) }.unwrap();
        let mut mi = Mirror::new();
        mi.reconcile(h.graph());
        assert_eq!(mi.snarl.node_ids().count(), 2);
        let wires: Vec<_> = mi.snarl.wires().collect();
        assert_eq!(wires.len(), 1);
        assert_eq!(wires[0].1.input, 0); // input « a »

        // Undo the link, then the last node: the mirror follows.
        h.undo().unwrap();
        mi.reconcile(h.graph());
        assert_eq!(mi.snarl.wires().count(), 0);
        h.undo().unwrap();
        mi.reconcile(h.graph());
        assert_eq!(mi.snarl.node_ids().count(), 1);
        h.redo().unwrap();
        mi.reconcile(h.graph());
        assert_eq!(mi.snarl.node_ids().count(), 2);
    }

    #[test]
    fn mirror_shows_only_the_open_component() {
        let mut h = History::new(Graph::new());
        let b = add(&mut h, "texture.noise", 0.0);
        let m = add(&mut h, "texture.mix", 200.0);
        let s = add(&mut h, "output.screen", 400.0);
        { let c = command_connect(h.graph(), (b, "output"), (m, "a")); apply(&mut h, c, None) }.unwrap();
        { let c = command_connect(h.graph(), (m, "output"), (s, "input")); apply(&mut h, c, None) }.unwrap();
        let comp = apply(&mut h, Command::Group { nodes: vec![m], name: None }, None).unwrap().unwrap();
        let mut mi = Mirror::new();
        mi.reconcile(h.graph());
        // Root: noise, component, output; links go through the component's ports.
        assert_eq!(mi.snarl.node_ids().count(), 3);
        assert_eq!(mi.snarl.wires().count(), 2);
        // Inside the component: mix and its two ports, two internal links.
        mi.set_level(Some(comp));
        mi.reconcile(h.graph());
        assert_eq!(mi.snarl.node_ids().count(), 3);
        assert_eq!(mi.snarl.wires().count(), 2);
        assert!(mi.snarl_id(m).is_some() && mi.snarl_id(b).is_none());
        // The component disappears (undo): back to the root.
        h.undo().unwrap();
        mi.reconcile(h.graph());
        assert_eq!(mi.level(), None);
        assert_eq!(mi.snarl.node_ids().count(), 3);
    }

    #[test]
    fn linking_a_busy_input_replaces_the_link_in_one_history_entry() {
        let mut h = History::new(Graph::new());
        let b1 = add(&mut h, "texture.noise", 0.0);
        let b2 = add(&mut h, "texture.noise", 0.0);
        let m = add(&mut h, "texture.mix", 0.0);
        { let c = command_connect(h.graph(), (b1, "output"), (m, "a")); apply(&mut h, c, None) }.unwrap();
        { let c = command_connect(h.graph(), (b2, "output"), (m, "a")); apply(&mut h, c, None) }.unwrap();
        let l: Vec<_> = h.graph().links().collect();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].from.node, b2);
        h.undo().unwrap();
        assert_eq!(h.graph().links().next().unwrap().from.node, b1);
        // Linking identically does nothing.
        let rev = h.graph().revision();
        { let c = command_connect(h.graph(), (b1, "output"), (m, "a")); apply(&mut h, c, None) }.unwrap();
        assert_eq!(h.graph().revision(), rev);
    }

    #[test]
    fn link_of_incompatible_types_is_refused_by_the_graph() {
        let mut h = History::new(Graph::new());
        let lfo = add(&mut h, "value.lfo", 0.0);
        let m = add(&mut h, "texture.mix", 0.0);
        assert!({ let c = command_connect(h.graph(), (lfo, "output"), (m, "a")); apply(&mut h, c, None) }.is_err());
    }

    /// Link from `b` to input « a » of `m`, mirrored in the editor.
    fn linked(h: &mut History) -> (NodeId, NodeId, Mirror) {
        let b = add(h, "texture.noise", 0.0);
        let m = add(h, "texture.mix", 200.0);
        { let c = command_connect(h.graph(), (b, "output"), (m, "a")); apply(h, c, None) }.unwrap();
        let mut mi = Mirror::new();
        mi.reconcile(h.graph());
        (b, m, mi)
    }

    #[test]
    fn wire_dropped_by_a_gesture_stays_deleted_after_a_move() {
        let mut h = History::new(Graph::new());
        let (b, m, mut mi) = linked(&mut h);
        // Ctrl + drag from the input: the editor picks the wire up by itself, then the drop lands in empty space.
        let in_pin = InPinId { node: mi.snarl_id(m).unwrap(), input: 0 };
        mi.snarl.drop_inputs(in_pin);
        assert_eq!(mi.snarl.wires().count(), 0);
        let cmd = command_dropped(h.graph(), &mi.snarl, &[], &[in_pin]).expect("the dropped wire is deleted");
        apply(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().links().count(), 0);
        // Moving a node changes the revision: the editor must not bring the wire back.
        apply(&mut h, Command::MoveNode { node: b, position: [5.0, 5.0] }, None).unwrap();
        mi.reconcile(h.graph());
        assert_eq!(h.graph().links().count(), 0);
        assert_eq!(mi.snarl.wires().count(), 0);
        // One undo per entry: the move, then the deletion, which restores the link everywhere.
        h.undo().unwrap();
        h.undo().unwrap();
        mi.reconcile(h.graph());
        assert_eq!(h.graph().links().count(), 1);
        assert_eq!(mi.snarl.wires().count(), 1);
    }

    #[test]
    fn cancelled_gesture_brings_the_wire_back_without_touching_the_graph() {
        let mut h = History::new(Graph::new());
        let (_, m, mut mi) = linked(&mut h);
        let in_pin = InPinId { node: mi.snarl_id(m).unwrap(), input: 0 };
        mi.snarl.drop_inputs(in_pin);
        // Released outside the canvas: nothing is dropped, the per-frame sync restores the wire.
        assert!(command_dropped(h.graph(), &mi.snarl, &[], &[in_pin]).is_some());
        let ids = snarl_ids(&mi.snarl);
        sync_wires(h.graph(), &mut mi.snarl, &ids);
        assert_eq!(mi.snarl.wires().count(), 1);
        assert_eq!(h.graph().links().count(), 1);
        // Nothing to commit once the editor and the graph agree.
        let mut synced = Mirror::new();
        synced.reconcile(h.graph());
        assert!(command_dropped(h.graph(), &synced.snarl, &[], &[in_pin]).is_none());
    }

    fn sources(h: &History, to: NodeId) -> Vec<(NodeId, String)> {
        let mut v: Vec<_> = h.graph().links().filter(|l| l.to.node == to).map(|l| (l.from.node, l.to.port.clone())).collect();
        v.sort();
        v
    }

    fn out_pin(mi: &Mirror, n: NodeId) -> OutPinId {
        OutPinId { node: mi.snarl_id(n).unwrap(), output: 0 }
    }

    fn in_pin(mi: &Mirror, n: NodeId, input: usize) -> InPinId {
        InPinId { node: mi.snarl_id(n).unwrap(), input }
    }

    /// A wire from the output of `from` released on input `input` of `to`, as the viewer's
    /// `connect` handles it.
    fn release(h: &mut History, mi: &mut Mirror, from: NodeId, to: NodeId, input: usize) -> Result<(), String> {
        let (from, to) = (out_pin(mi, from), in_pin(mi, to, input));
        rewire(h, &mut mi.snarl, from, to)
    }

    #[test]
    fn picked_up_wire_released_on_another_input_moves_the_link() {
        let mut h = History::new(Graph::new());
        let (b, m, mut mi) = linked(&mut h);
        // Ctrl + drag from input « a »: the editor removes the wire and drags its source.
        mi.snarl.drop_inputs(in_pin(&mi, m, 0));
        release(&mut h, &mut mi, b, m, 1).unwrap();
        assert_eq!(sources(&h, m), vec![(b, "b".to_string())]);
        h.undo().unwrap();
        assert_eq!(sources(&h, m), vec![(b, "a".to_string())]);
    }

    #[test]
    fn picked_up_wire_released_on_its_own_input_stays() {
        let mut h = History::new(Graph::new());
        let (b, m, mut mi) = linked(&mut h);
        let revision = h.graph().revision();
        mi.snarl.drop_inputs(in_pin(&mi, m, 0));
        release(&mut h, &mut mi, b, m, 0).unwrap();
        assert_eq!(sources(&h, m), vec![(b, "a".to_string())]);
        assert_eq!(h.graph().revision(), revision, "nothing changed: no history entry");
    }

    #[test]
    fn wires_picked_up_from_an_output_replace_the_source_of_a_busy_input() {
        let mut h = History::new(Graph::new());
        let (b, m, _) = linked(&mut h);
        let other = add(&mut h, "texture.noise", 400.0);
        let mut mi = Mirror::new();
        mi.reconcile(h.graph());
        // Ctrl + drag from the output of `b`: the input of `m` is dragged to another source. The
        // old link is both picked up by the gesture and replaced by the new one.
        mi.snarl.drop_outputs(out_pin(&mi, b));
        release(&mut h, &mut mi, other, m, 0).unwrap();
        assert_eq!(sources(&h, m), vec![(other, "a".to_string())]);
        h.undo().unwrap();
        assert_eq!(sources(&h, m), vec![(b, "a".to_string())]);
    }

    #[test]
    fn wires_picked_up_from_an_output_and_put_back_are_all_kept() {
        let mut h = History::new(Graph::new());
        let (b, m, _) = linked(&mut h);
        { let c = command_connect(h.graph(), (b, "output"), (m, "b")); apply(&mut h, c, None) }.unwrap();
        let mut mi = Mirror::new();
        mi.reconcile(h.graph());
        mi.snarl.drop_outputs(out_pin(&mi, b));
        // The editor connects the dragged inputs one by one.
        for input in [0, 1] {
            release(&mut h, &mut mi, b, m, input).unwrap();
        }
        assert_eq!(sources(&h, m), vec![(b, "a".to_string()), (b, "b".to_string())]);
    }

    #[test]
    fn new_wire_onto_a_busy_input_replaces_its_link() {
        let mut h = History::new(Graph::new());
        let (b, m, _) = linked(&mut h);
        let other = add(&mut h, "texture.noise", 400.0);
        let mut mi = Mirror::new();
        mi.reconcile(h.graph());
        release(&mut h, &mut mi, other, m, 0).unwrap();
        assert_eq!(sources(&h, m), vec![(other, "a".to_string())]);
        h.undo().unwrap();
        assert_eq!(sources(&h, m), vec![(b, "a".to_string())]);
    }

    #[test]
    fn a_resize_gesture_is_one_history_entry() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.noise", 0.0);
        for _ in 0..3 {
            apply_resize(&mut h, n, [10.0, 5.0], 1).unwrap();
        }
        let first = [Node::SIZE_DEFAULT[0] + 30.0, Node::SIZE_DEFAULT[1] + 15.0];
        assert_eq!(h.graph().node(n).unwrap().size, Some(first));
        // A second drag is another entry.
        apply_resize(&mut h, n, [10.0, 0.0], 2).unwrap();
        h.undo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().size, Some(first));
        h.undo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().size, None);
        // Double-click: back to the automatic size, undoable.
        h.redo().unwrap();
        apply(&mut h, Command::ResizeNode { node: n, size: None }, None).unwrap();
        assert_eq!(h.graph().node(n).unwrap().size, None);
        h.undo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().size, Some(first));
    }

    #[test]
    fn editor_move_becomes_a_single_move_node_per_gesture() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.noise", 10.0);
        let mut mi = Mirror::new();
        mi.reconcile(h.graph());
        let s = mi.snarl_id(n).unwrap();
        for x in [20.0, 35.0, 50.0] {
            mi.snarl.get_node_info_mut(s).unwrap().pos = to_editor([x, 7.0]);
            apply_moves(&mut h, &mi, 1, &[]).unwrap();
        }
        assert_eq!(h.graph().node(n).unwrap().position, [50.0, 7.0]);
        h.undo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().position, [10.0, 0.0]);
        // Nothing to carry over when editor and graph match.
        mi.reconcile(h.graph());
        assert!(mi.moves(h.graph()).is_empty());
    }

    #[test]
    fn dragging_a_slider_is_one_history_entry() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.mix", 0.0);
        for (i, v) in [0.1, 0.2, 0.3, 0.4].into_iter().enumerate() {
            let _ = i;
            set(&mut h, n, "factor", ParamValue::Float(v), 7).unwrap();
        }
        assert_eq!(h.graph().node(n).unwrap().params["factor"], ParamValue::Float(0.4));
        h.undo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().params["factor"], ParamValue::Float(0.5));
        h.redo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().params["factor"], ParamValue::Float(0.4));
        // A new gesture is a new entry.
        set(&mut h, n, "factor", ParamValue::Float(0.9), 8).unwrap();
        h.undo().unwrap();
        assert_eq!(h.graph().node(n).unwrap().params["factor"], ParamValue::Float(0.4));
    }

    #[test]
    fn deleting_several_nodes_is_undone_in_one_go() {
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.noise", 0.0);
        let b = add(&mut h, "texture.mix", 0.0);
        { let c = command_connect(h.graph(), (a, "output"), (b, "a")); apply(&mut h, c, None) }.unwrap();
        apply(&mut h, command_delete(&[a, b]), None).unwrap();
        assert_eq!(h.graph().nodes().count(), 0);
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), 2);
        assert_eq!(h.graph().links().count(), 1);
    }

    #[test]
    fn clearing_an_input_removes_its_links() {
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.noise", 0.0);
        let b = add(&mut h, "texture.mix", 0.0);
        { let c = command_connect(h.graph(), (a, "output"), (b, "a")); apply(&mut h, c, None) }.unwrap();
        { let c = command_clear_input(h.graph(), b, "a"); apply(&mut h, c, None) }.unwrap();
        assert_eq!(h.graph().links().count(), 0);
        // Empty: no extra history entry.
        let rev = h.graph().revision();
        { let c = command_clear_input(h.graph(), b, "a"); apply(&mut h, c, None) }.unwrap();
        assert_eq!(h.graph().revision(), rev);
    }

    #[test]
    fn moving_a_group_is_one_history_entry() {
        let mut h = History::new(Graph::new());
        let (a, b, c) = (add(&mut h, "texture.noise", 0.0), add(&mut h, "texture.noise", 100.0), add(&mut h, "texture.noise", 200.0));
        let mut mi = Mirror::new();
        mi.reconcile(h.graph());
        for dx in [10.0, 25.0, 40.0] {
            for (n, x0) in [(a, 0.0), (b, 100.0)] {
                mi.snarl.get_node_info_mut(mi.snarl_id(n).unwrap()).unwrap().pos = to_editor([x0 + dx, 0.0]);
            }
            apply_moves(&mut h, &mi, 3, &[]).unwrap();
        }
        assert_eq!(h.graph().node(a).unwrap().position, [40.0, 0.0]);
        assert_eq!(h.graph().node(b).unwrap().position, [140.0, 0.0]);
        assert_eq!(h.graph().node(c).unwrap().position, [200.0, 0.0]);
        h.undo().unwrap();
        assert_eq!(h.graph().node(a).unwrap().position, [0.0, 0.0]);
        assert_eq!(h.graph().node(b).unwrap().position, [100.0, 0.0]);
        // The three adds remain undoable one by one: the move left only one entry.
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), 2);
    }

    #[test]
    fn manual_selection_follows_the_moved_node() {
        let mut h = History::new(Graph::new());
        let (a, b) = (add(&mut h, "texture.noise", 0.0), add(&mut h, "texture.noise", 100.0));
        let mut mi = Mirror::new();
        mi.reconcile(h.graph());
        mi.snarl.get_node_info_mut(mi.snarl_id(a).unwrap()).unwrap().pos = to_editor([30.0, 5.0]);
        apply_moves(&mut h, &mi, 1, &[a, b]).unwrap();
        assert_eq!(h.graph().node(b).unwrap().position, [130.0, 5.0]);
        h.undo().unwrap();
        assert_eq!(h.graph().node(b).unwrap().position, [100.0, 0.0]);
    }

    #[test]
    fn resize_is_clamped_and_skipped_when_unchanged() {
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.noise", 0.0);
        // Automatic size (the thumbnail size) grown by 40 x 20.
        let cmd = command_resize(h.graph(), a, [40.0, 20.0]).unwrap();
        assert_eq!(cmd, Command::ResizeNode { node: a, size: Some([Node::SIZE_DEFAULT[0] + 40.0, Node::SIZE_DEFAULT[1] + 20.0]) });
        // No change: no command. Beyond the minimum: clamped to it.
        assert!(command_resize(h.graph(), a, [0.0, 0.0]).is_none());
        let shrink = command_resize(h.graph(), a, [-1000.0, -1000.0]).unwrap();
        assert_eq!(shrink, Command::ResizeNode { node: a, size: Some(Node::SIZE_MIN) });
        apply(&mut h, shrink, None).unwrap();
        assert!(command_resize(h.graph(), a, [-1.0, -1.0]).is_none(), "already at the minimum");
    }

    #[test]
    fn frame_groups_and_moves_its_nodes_in_one_step() {
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.noise", 0.0);
        let b = add(&mut h, "texture.noise", 100.0);
        let outside = add(&mut h, "texture.noise", 2000.0);
        let c = command_wrap(h.graph(), &[a, b], "Sources").unwrap();
        apply(&mut h, c, None).unwrap();
        let frame = h.graph().comments().next().unwrap().clone();
        assert_eq!(frame.title, "Sources");
        let inside = nodes_in_frame(h.graph(), &frame);
        assert_eq!(inside, vec![a, b]);
        let cmd = command_move_frame(h.graph(), frame.id, &inside, [50.0, 10.0]).unwrap();
        apply(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().node(a).unwrap().position, [50.0, 10.0]);
        assert_eq!(h.graph().node(outside).unwrap().position, [2000.0, 0.0]);
        assert_eq!(h.graph().comment(frame.id).unwrap().position[0], frame.position[0] + 50.0);
        h.undo().unwrap();
        assert_eq!(h.graph().node(a).unwrap().position, [0.0, 0.0]);
        assert_eq!(h.graph().comment(frame.id).unwrap().position, frame.position);
    }
}
