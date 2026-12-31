//! Writing the surfaces in the graph: the node of the chosen output, made if needed, in a single
//! undo step. The list is read again when it is written: nothing changed meanwhile is lost.

use projekt_graph::surfaces::{Shape, add_surface, find_surface, write_surfaces};
use projekt_graph::{Command, Graph, History, NodeId, ParamValue};
use projekt_i18n::t;

use crate::mapping::chain::{SURFACES, shifted_after, shifting_node};
use crate::mapping::{surfaces, targets};
use crate::sync;

const OUTPUT: &str = "output.screen";
/// Room kept around a new node, in graph units.
const NODE_ROOM: [f32; 2] = [280.0, 160.0];

/// A surface to write, in the coordinates of the output.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub name: String,
    /// The surface to correct; a new one otherwise, or if it is gone.
    pub target: Option<u32>,
    pub shape: Shape,
    pub cols: usize,
    pub rows: usize,
    pub points: Vec<[f32; 2]>,
}

/// Outputs to a screen.
pub fn outputs(g: &Graph) -> Vec<NodeId> {
    g.nodes().filter(|n| n.kind == OUTPUT).map(|n| n.id).collect()
}

/// Surface nodes before an output, the nearest first.
pub fn surface_nodes(g: &Graph, output: NodeId) -> Vec<NodeId> {
    targets(g, output).into_iter().filter(|n| g.node(*n).is_some_and(|n| n.kind == SURFACES)).collect()
}

/// The node that deforms the image between `node` and the output, if there is one.
pub fn deformed_after(g: &Graph, output: NodeId, node: NodeId) -> Option<NodeId> {
    if shifted_after(g, output, node) { shifting_node(g, output, node) } else { None }
}

/// Writes the surfaces in `node`, or in a new node right before `output`. Gives the node and the
/// identifier of each surface, in the same order. All or nothing.
pub fn write(h: &mut History, output: NodeId, node: Option<NodeId>, items: &[Item]) -> Result<(NodeId, Vec<u32>), String> {
    let g = h.graph();
    let mut list = match node {
        Some(n) if g.node(n).is_none_or(|n| n.kind != SURFACES) => return Err(t!("facade.error.node_gone")),
        Some(n) => surfaces::read(g, n)?,
        None => Vec::new(),
    };
    let mut ids = Vec::with_capacity(items.len());
    for item in items {
        let index = match item.target.and_then(|id| find_surface(&list, id)) {
            Some(i) => i,
            None => {
                let name = surfaces::free_name(&list, item.name.trim());
                add_surface(&mut list, item.shape, &name).ok_or_else(|| t!("facade.error.too_many", max = projekt_graph::surfaces::MAX_SURFACES))?
            }
        };
        let s = &mut list[index];
        (s.shape, s.cols, s.rows, s.points) = (item.shape, item.cols, item.rows, item.points.clone());
        ids.push(s.id);
    }
    if let Some(n) = node {
        surfaces::write(h, n, &list, None)?;
        return Ok((n, ids));
    }

    let out = g.node(output).filter(|n| n.kind == OUTPUT).ok_or_else(|| t!("facade.error.output_gone"))?;
    let new = g.next_node_id();
    let mut position = [out.position[0] - NODE_ROOM[0], out.position[1]];
    let taken = |p: [f32; 2]| g.nodes().any(|n| n.parent == out.parent && (0..2).all(|k| (n.position[k] - p[k]).abs() < NODE_ROOM[k]));
    while taken(position) {
        position[1] += NODE_ROOM[1] / 2.0;
    }
    let mut commands = vec![Command::AddNode { kind: SURFACES.into(), position, name: None }];
    if out.parent.is_some() {
        commands.push(Command::Reparent { nodes: vec![new], parent: out.parent });
    }
    commands.push(Command::SetParam { node: new, param: "surfaces".into(), value: ParamValue::Text(write_surfaces(&list)) });
    // What the output showed becomes the source of the surfaces.
    if let Some(link) = g.links().find(|l| l.to.node == output && l.to.port == "input") {
        let from = (link.from.node, link.from.port.clone());
        commands.push(Command::Disconnect { from: from.clone(), to: (output, "input".into()) });
        commands.push(Command::Connect { from, to: (new, "input_1".into()) });
    }
    commands.push(Command::Connect { from: (new, "output".into()), to: (output, "input".into()) });
    sync::apply(h, Command::Batch(commands), None)?;
    Ok((new, ids))
}
