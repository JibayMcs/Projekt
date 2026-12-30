//! The points of a `channels.projector_align` in the graph, and the nodes around it.
//!
//! Every edit goes through [`edit`]: it reads the list in the graph at that very moment, changes
//! it and writes it back. No copy read earlier in the frame, or before a computation, is written.

use std::collections::BTreeSet;

use projekt_graph::projector_solve::{AlignPoint, SolveOptions, parse_points, write_points};
use projekt_graph::{Command, Graph, History, NodeId, ParamValue, registry};

use crate::sync;

/// The node that finds the projector.
pub const KIND: &str = "channels.projector_align";
/// The render whose objects are the model.
pub const RENDER: &str = "texture.render3d";
const PAIRS: &str = "pairs";
const CAMERA_INPUT: &str = "camera";

fn param(g: &Graph, node: NodeId, name: &str) -> Option<ParamValue> {
    let n = g.node(node)?;
    n.params.get(name).cloned().or_else(|| registry().get(&n.kind)?.param(name).map(|p| p.default.clone()))
}

fn text(g: &Graph, node: NodeId) -> String {
    match param(g, node, PAIRS) {
        Some(ParamValue::Text(t)) => t,
        _ => String::new(),
    }
}

/// The points of `node`, in the order of their numbers.
pub fn read(g: &Graph, node: NodeId) -> Result<Vec<AlignPoint>, String> {
    parse_points(&text(g, node))
}

/// Changes the points of `node`, read again in the graph. `key`: gesture the edit belongs to (one
/// undo step for all its edits), `None` for a step of its own. Nothing is written when nothing
/// changes, nor over a list that cannot be read.
pub fn edit(h: &mut History, node: NodeId, key: Option<&str>, change: impl FnOnce(&mut Vec<AlignPoint>)) -> Result<bool, String> {
    if h.graph().node(node).is_none() {
        return Ok(false);
    }
    let before = read(h.graph(), node)?;
    let mut points = before.clone();
    change(&mut points);
    if points == before {
        return Ok(false);
    }
    let value = write_points(&points);
    // The node would refuse what cannot be read back (too many points).
    parse_points(&value)?;
    sync::apply(h, Command::SetParam { node, param: PAIRS.into(), value: ParamValue::Text(value) }, key).map(|_| true)
}

/// Edit of the point `i` of `list`, the list as it is shown: nothing if it is another point by now.
pub fn on_point(list: &[AlignPoint], i: usize, change: impl FnOnce(&mut AlignPoint)) -> impl FnOnce(&mut Vec<AlignPoint>) {
    let model = list.get(i).map(|p| p.model);
    move |now| {
        if let Some(p) = now.get_mut(i).filter(|p| Some(p.model) == model) {
            change(p);
        }
    }
}

/// Edit removing the points `doomed` of `list`, the list as it is shown.
pub fn without(list: &[AlignPoint], doomed: BTreeSet<usize>) -> impl FnOnce(&mut Vec<AlignPoint>) + use<> {
    let models: Vec<(usize, [f64; 3])> = doomed.into_iter().filter_map(|i| Some((i, list.get(i)?.model))).collect();
    move |now| {
        let mut i = 0;
        now.retain(|p| {
            i += 1;
            !models.contains(&(i - 1, p.model))
        });
    }
}

/// What the node knows of the projector, as the engine reads it.
pub fn options(g: &Graph, node: NodeId) -> SolveOptions {
    let float = |name: &str| match param(g, node, name) {
        Some(ParamValue::Float(v)) => f64::from(v),
        Some(ParamValue::Int(v)) => f64::from(v),
        _ => 0.0,
    };
    let on = |name: &str| matches!(param(g, node, name), Some(ParamValue::Bool(true)));
    SolveOptions {
        width: float("width").max(1.0),
        height: float("height").max(1.0),
        fov: on("lock_fov").then(|| float("fov")),
        shift: on("lock_shift").then(|| [float("shift_x"), float("shift_y")]),
        tolerance: float("tolerance").max(0.0),
    }
}

/// Command giving the node the size of the image of its render.
pub fn size_command(node: NodeId, (w, h): (u32, u32)) -> Command {
    let set = |name: &str, v: u32| Command::SetParam { node, param: name.into(), value: ParamValue::Int(v as i32) };
    Command::Batch(vec![set("width", w), set("height", h)])
}

fn is_kind(g: &Graph, node: NodeId, kind: &str) -> bool {
    g.node(node).is_some_and(|n| n.kind == kind)
}

/// The aligned projector linked to the camera of `render`.
pub fn aligned_of(g: &Graph, render: NodeId) -> Option<NodeId> {
    g.effective_inputs(render).remove(CAMERA_INPUT).filter(|n| is_kind(g, *n, KIND))
}

/// The Render 3D that `node` drives (the first one).
pub fn render_of(g: &Graph, node: NodeId) -> Option<NodeId> {
    g.nodes().filter(|n| n.kind == RENDER).map(|n| n.id).filter(|r| aligned_of(g, *r) == Some(node)).min()
}

/// The nodes selected, plus the aligned projector of each Render 3D among them: the mapping mode
/// started from the render edits the projector.
pub fn with_aligned(g: &Graph, selected: &[NodeId]) -> Vec<NodeId> {
    selected.iter().flat_map(|n| [aligned_of(g, *n).filter(|_| is_kind(g, *n, RENDER)), Some(*n)]).flatten().collect()
}

/// Nodes linked to the object inputs of `render`, in the order of the inputs.
pub fn objects_of(g: &Graph, render: NodeId) -> Vec<NodeId> {
    let mut objects: Vec<(u32, NodeId)> =
        g.effective_inputs(render).into_iter().filter_map(|(port, n)| Some((port.strip_prefix("object")?.parse().ok()?, n))).collect();
    objects.sort_unstable();
    objects.into_iter().map(|(_, n)| n).collect()
}

/// The first place from `at` downwards where a node covers no other one of the same level.
fn free_place(g: &Graph, parent: Option<NodeId>, at: [f32; 2]) -> [f32; 2] {
    // The real height of a node is only known once drawn: a preview and a few ports.
    let (width, height) = (sync::SIZE_NODE[0] + 40.0, sync::SIZE_NODE[1] + 160.0);
    let mut rows: Vec<f32> = g.nodes().filter(|n| n.parent == parent && (n.position[0] - at[0]).abs() < width).map(|n| n.position[1]).collect();
    rows.sort_by(f32::total_cmp);
    let y = rows.into_iter().fold(at[1], |y, other| if (other - y).abs() < height { other + height } else { y });
    [at[0], y]
}

/// Command creating an aligned projector for `render`, whose image is `size`, and linking it to
/// its camera instead of what is there: a single batch. Returns the id of the new node too.
pub fn create_command(g: &Graph, render: NodeId, size: (u32, u32)) -> Option<(Command, NodeId)> {
    let r = g.node(render).filter(|n| n.kind == RENDER)?;
    let id = g.next_node_id();
    let old = g.links().find(|l| l.to.node == render && l.to.port == CAMERA_INPUT);
    let position = free_place(g, r.parent, [r.position[0] - 240.0, r.position[1]]);
    let mut commands = vec![Command::AddNode { kind: KIND.into(), position, name: None }];
    if r.parent.is_some() {
        commands.push(Command::Reparent { nodes: vec![id], parent: r.parent });
    }
    commands.push(size_command(id, size));
    if let Some(l) = old {
        commands.push(Command::Disconnect { from: (l.from.node, l.from.port.clone()), to: (render, CAMERA_INPUT.into()) });
    }
    commands.push(Command::Connect { from: (id, "output".into()), to: (render, CAMERA_INPUT.into()) });
    Some((Command::Batch(commands), id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(h: &mut History, kind: &str) -> NodeId {
        sync::apply(h, Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }, None).unwrap().unwrap()
    }

    fn point(x: f64) -> AlignPoint {
        AlignPoint { model: [x, 0.0, 0.0], place: None, off: false }
    }

    #[test]
    fn the_projector_is_created_and_linked_in_one_step() {
        let mut h = History::new(Graph::new());
        let render = add(&mut h, RENDER);
        let camera = add(&mut h, "channels.camera3d");
        sync::apply(&mut h, Command::Connect { from: (camera, "output".into()), to: (render, "camera".into()) }, None).unwrap();
        assert_eq!(aligned_of(h.graph(), render), None);
        let (command, id) = create_command(h.graph(), render, (1280, 800)).unwrap();
        sync::apply(&mut h, command, None).unwrap();
        assert_eq!((aligned_of(h.graph(), render), render_of(h.graph(), id)), (Some(id), Some(render)));
        let o = options(h.graph(), id);
        assert_eq!((o.width, o.height, o.fov, o.shift, o.tolerance), (1280.0, 800.0, None, None, 5.0));
        assert_eq!(with_aligned(h.graph(), &[camera, render]), [camera, id, render]);
        h.undo().unwrap();
        assert!(h.graph().node(id).is_none());
        assert_eq!(h.graph().effective_inputs(render).get("camera"), Some(&camera), "the camera is back");
        assert!(create_command(h.graph(), camera, (1, 1)).is_none());
    }

    #[test]
    fn the_projector_covers_no_other_node() {
        let mut h = History::new(Graph::new());
        let render = add(&mut h, RENDER);
        for y in [0.0, 150.0, 2000.0] {
            sync::apply(&mut h, Command::AddNode { kind: "geometry.cube".into(), position: [-200.0, y], name: None }, None).unwrap();
        }
        let (command, id) = create_command(h.graph(), render, (1280, 720)).unwrap();
        sync::apply(&mut h, command, None).unwrap();
        let y = h.graph().node(id).unwrap().position[1];
        assert!(y > 300.0 && y < 1000.0, "{y}");
    }

    #[test]
    fn an_edit_starts_from_the_list_in_the_graph() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, KIND);
        assert!(edit(&mut h, n, None, |p| p.push(point(1.0))).unwrap());
        // Written by someone else (undo, MCP) after a copy was read.
        let copy = read(h.graph(), n).unwrap();
        assert!(edit(&mut h, n, None, |p| p.push(point(2.0))).unwrap());
        assert!(edit(&mut h, n, None, |p| p[0].off = true).unwrap());
        let now = read(h.graph(), n).unwrap();
        assert_eq!((copy.len(), now.len(), now[0].off), (1, 2, true));
        // Nothing changed: no undo step.
        let revision = h.graph().revision();
        assert!(!edit(&mut h, n, None, |p| p[0].off = true).unwrap());
        assert_eq!(h.graph().revision(), revision);
        // Unreadable: left as it is.
        sync::apply(&mut h, Command::SetParam { node: n, param: "pairs".into(), value: ParamValue::Text("[{".into()) }, None).unwrap();
        assert!(edit(&mut h, n, None, |p| p.clear()).is_err());
        assert_eq!(text(h.graph(), n), "[{");
        assert!(!edit(&mut h, NodeId(999), None, |p| p.clear()).unwrap(), "the node is gone");
    }

    #[test]
    fn there_is_a_limit_to_the_number_of_points() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, KIND);
        let many = projekt_graph::projector_solve::MAX_PAIRS;
        assert!(edit(&mut h, n, None, |p| p.extend((0..many).map(|i| point(i as f64)))).unwrap());
        assert!(edit(&mut h, n, None, |p| p.push(point(-1.0))).is_err());
        assert_eq!(read(h.graph(), n).unwrap().len(), many);
    }
}
