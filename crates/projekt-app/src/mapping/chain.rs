//! Which nodes the mapping mode aligns on an output, and which ones come after them. Pure
//! functions of the graph.

use std::collections::BTreeSet;

use projekt_graph::{Graph, NodeId};

/// The node of the mapping surfaces, edited by [`super::surfaces`].
pub const SURFACES: &str = "texture.surfaces";

/// Kinds of node the mode can align.
pub const KINDS: [&str; 6] =
    ["texture.corner_pin", "texture.grid_warp", "texture.mask_shape", "texture.edge_blend", SURFACES, crate::framing::projector_align::points::KIND];

/// Kinds that move the pixels: after the target, they shift the alignment.
const GEOMETRIC: [&str; 12] = [
    "texture.corner_pin",
    "texture.grid_warp",
    "texture.crop",
    "texture.lens_distort",
    "texture.mirror",
    "texture.tile",
    "texture.transform",
    "texture.remap",
    "texture.displace",
    "texture.layout",
    "texture.projection",
    SURFACES,
];

/// Nodes of mapping upstream of `output`, the nearest to the output first.
pub fn targets(g: &Graph, output: NodeId) -> Vec<NodeId> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    let mut queue = std::collections::VecDeque::from([output]);
    while let Some(n) = queue.pop_front() {
        if !seen.insert(n) {
            continue;
        }
        if n != output && g.node(n).is_some_and(|x| KINDS.contains(&x.kind.as_str())) {
            found.push(n);
        }
        queue.extend(g.effective_inputs(n).into_values());
    }
    found
}

/// Output on which `node` can be aligned: the first of `outputs` that has it among its targets.
pub fn output_of(g: &Graph, node: NodeId, outputs: &[NodeId]) -> Option<NodeId> {
    outputs.iter().copied().find(|o| targets(g, *o).contains(&node))
}

/// Target at the start: the last selected node if it is one of `targets`, else the nearest to the output.
pub fn default_target(targets: &[NodeId], selected: &[NodeId]) -> Option<NodeId> {
    selected.iter().rev().find(|n| targets.contains(n)).copied().or_else(|| targets.first().copied())
}

/// True if a node that moves the pixels sits between `target` and `output`.
pub fn shifted_after(g: &Graph, output: NodeId, target: NodeId) -> bool {
    /// `Some(shifted)` if `target` is reachable from `n`: `shifted` is true if some path crosses a geometric node.
    /// `path` holds the nodes of the current path only (cycle guard), so no branch hides another.
    fn walk(g: &Graph, n: NodeId, target: NodeId, path: &mut BTreeSet<NodeId>) -> Option<bool> {
        if n == target {
            return Some(false);
        }
        if !path.insert(n) {
            return None;
        }
        let own = g.node(n).is_some_and(|x| GEOMETRIC.contains(&x.kind.as_str()));
        let mut result: Option<bool> = None;
        for s in g.effective_inputs(n).into_values() {
            if let Some(later) = walk(g, s, target, path) {
                result = Some(result.unwrap_or(false) || later || own);
            }
        }
        path.remove(&n);
        result
    }
    // The output node itself is not a transform: start from its sources.
    g.effective_inputs(output).into_values().any(|s| walk(g, s, target, &mut BTreeSet::new()) == Some(true))
}

/// The node to look at when [`shifted_after`] is true: among the nodes that move the pixels between
/// `target` and `output`, the last one, nearest to the output.
pub fn shifting_node(g: &Graph, output: NodeId, target: NodeId) -> Option<NodeId> {
    let mut seen = BTreeSet::from([output]);
    let mut queue: std::collections::VecDeque<NodeId> = g.effective_inputs(output).into_values().collect();
    while let Some(n) = queue.pop_front() {
        // Neither the target itself nor what feeds it moves the image after it.
        if n == target || !seen.insert(n) {
            continue;
        }
        if g.node(n).is_some_and(|x| GEOMETRIC.contains(&x.kind.as_str())) && feeds(g, target, n) {
            return Some(n);
        }
        queue.extend(g.effective_inputs(n).into_values());
    }
    None
}

/// True if `source` is upstream of `node`.
fn feeds(g: &Graph, source: NodeId, node: NodeId) -> bool {
    let mut seen = BTreeSet::new();
    let mut queue = vec![node];
    while let Some(n) = queue.pop() {
        if n == source {
            return true;
        }
        if seen.insert(n) {
            queue.extend(g.effective_inputs(n).into_values());
        }
    }
    false
}
