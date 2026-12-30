//! Automatic arrangement: lays out the nodes of a level (root or component) from left to
//! right following the flow. Each node goes in a column equal to its depth from the
//! sources; the order within a column reduces wire crossings (barycenter sweeps); the
//! spacing follows the estimated size of each node.
//!
//! The result is a [`Command::Batch`] of [`Command::MoveNode`]: a single undo step.

use std::collections::{BTreeMap, BTreeSet};

use crate::{Command, Graph, NodeId, PortType};

/// Horizontal gap between two columns (graph units).
pub const COLUMN_GAP: f32 = 96.0;
/// Vertical gap between two nodes of the same column (graph units).
pub const ROW_GAP: f32 = 48.0;
/// Width of a node on screen, in graph units (168 wide preview and margins).
pub const NODE_WIDTH: f32 = 200.0;
/// Number of barycenter sweeps (alternating forward and backward).
const SWEEPS: usize = 8;

/// Estimated size of a node, in graph units: header, port rows (stacked), body (image
/// preview, curve and its legend, value), modulation badges. Deliberately generous estimate:
/// it is used to space the nodes, not to draw them, and it must never be below the height the
/// editor draws (measured in `tests::estimate_covers_the_drawn_heights`).
pub fn estimated_size(g: &Graph, id: NodeId) -> [f32; 2] {
    let Some(n) = g.node(id) else { return [NODE_WIDTH, HEADER + ROW] };
    let inputs = g.inputs_of(id).len() as f32;
    let outputs = g.outputs_of(id);
    let body = if g.is_component(id) {
        PREVIEW_HEIGHT + 2.0 * ROW
    } else if outputs.iter().any(|p| p.type_ == PortType::Texture) || n.kind == "output.screen" {
        PREVIEW_HEIGHT + ROW
    } else if outputs.iter().any(|p| p.type_ == PortType::Channels) {
        CURVE_HEIGHT + legend_lines(g, id) * LEGEND_LINE + ROW
    } else {
        ROW
    };
    let height = HEADER + inputs * ROW + body + outputs.len() as f32 * ROW + n.bindings.len() as f32 * BADGE;
    [NODE_WIDTH, height]
}

/// Header band of a node and the margins of its card.
const HEADER: f32 = 48.0;
/// Height of a port row, and of a line of text under a preview (costs, summary).
const ROW: f32 = 24.0;
/// Height of an image preview (on screen: 94.5).
const PREVIEW_HEIGHT: f32 = 96.0;
/// Curves of a Channels node and one line of their legend (one column up to 4 channels, two
/// beyond, at most 12 channels then a "more" line).
const CURVE_HEIGHT: f32 = 48.0;
const LEGEND_LINE: f32 = 20.0;
const LEGEND_MAX: usize = 12;
/// Modulation badge: its source may wrap on two lines.
const BADGE: f32 = 44.0;

/// Lines of the channels legend of a node: from its fixed channels, or the most it can show.
fn legend_lines(g: &Graph, id: NodeId) -> f32 {
    let count = g
        .node(id)
        .and_then(|n| crate::registry().get(&n.kind))
        .map(|d| d.channels.len())
        .filter(|c| *c > 0)
        .unwrap_or(LEGEND_MAX + 1);
    let shown = count.min(LEGEND_MAX);
    let columns = if count <= 4 { 1 } else { 2 };
    (shown.div_ceil(columns) + usize::from(count > LEGEND_MAX)) as f32
}

/// Command that arranges the nodes `nodes` (the selection), or all the nodes of the level
/// `level` if `nodes` is `None`. Nodes that are not in `level` are ignored.
pub fn arrange(g: &Graph, level: Option<NodeId>, nodes: Option<&[NodeId]>) -> Command {
    let chosen: Vec<NodeId> = match nodes {
        Some(s) => s.iter().copied().filter(|id| g.node(*id).is_some_and(|n| n.parent == level)).collect(),
        None => g.children(level).map(|n| n.id).collect(),
    };
    positions_command(g, &chosen)
}

/// Command that arranges all the levels of the graph (root and each component) at once.
pub fn arrange_all_levels(g: &Graph) -> Command {
    let mut levels: Vec<Option<NodeId>> = vec![None];
    levels.extend(g.nodes().filter(|n| g.is_component(n.id)).map(|n| Some(n.id)));
    let mut all = Vec::new();
    for level in levels {
        let ids: Vec<NodeId> = g.children(level).map(|n| n.id).collect();
        if let Command::Batch(v) = positions_command(g, &ids) {
            all.extend(v);
        }
    }
    Command::Batch(all)
}

/// Batch of moves for the nodes `ids` (only those that move are kept).
fn positions_command(g: &Graph, ids: &[NodeId]) -> Command {
    let moves = layout(g, ids)
        .into_iter()
        .filter(|(id, p)| g.node(*id).is_some_and(|n| n.position != *p))
        .map(|(node, position)| Command::MoveNode { node, position })
        .collect();
    Command::Batch(moves)
}

/// New positions (top-left corner) of the nodes `nodes`, arranged from left to right. Only
/// the links and bindings between nodes of `nodes` count. The origin is the top-left corner
/// of the old bounding box.
pub fn layout(g: &Graph, nodes: &[NodeId]) -> Vec<(NodeId, [f32; 2])> {
    let mut ids: Vec<NodeId> = nodes.to_vec();
    ids.sort_by(|a, b| {
        let pa = g.node(*a).map_or([0.0; 2], |n| n.position);
        let pb = g.node(*b).map_or([0.0; 2], |n| n.position);
        pa[1].total_cmp(&pb[1]).then(pa[0].total_cmp(&pb[0])).then(a.cmp(b))
    });
    ids.dedup();
    let n = ids.len();
    if n == 0 {
        return vec![];
    }
    let index_of: BTreeMap<NodeId, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();

    // Flow edges: links, binding and expression dependencies (the source channel is read first).
    let mut arcs: BTreeSet<(usize, usize)> = BTreeSet::new();
    for l in g.links() {
        if let (Some(&a), Some(&b)) = (index_of.get(&l.from.node), index_of.get(&l.to.node))
            && a != b
        {
            arcs.insert((a, b));
        }
    }
    for (i, id) in ids.iter().enumerate() {
        let Some(node) = g.node(*id) else { continue };
        let cited = node.expressions.values().flat_map(|e| e.source_ids());
        for source in node.bindings.values().map(|l| l.source).chain(cited) {
            if let Some(&a) = index_of.get(&source)
                && a != i
            {
                arcs.insert((a, i));
            }
        }
    }
    let mut outgoing: Vec<Vec<usize>> = vec![vec![]; n];
    for &(a, b) in &arcs {
        outgoing[a].push(b);
    }

    // Depth-first traversal: an edge to a node that is still open is a cycle, it is ignored.
    let mut state = vec![0u8; n];
    let mut finish = Vec::with_capacity(n);
    for start in 0..n {
        if state[start] != 0 {
            continue;
        }
        state[start] = 1;
        let mut stack = vec![(start, 0usize)];
        while let Some(&(v, k)) = stack.last() {
            if k < outgoing[v].len() {
                stack.last_mut().expect("stack not empty").1 += 1;
                let w = outgoing[v][k];
                if state[w] == 0 {
                    state[w] = 1;
                    stack.push((w, 0));
                }
            } else {
                state[v] = 2;
                finish.push(v);
                stack.pop();
            }
        }
    }
    let mut finish_rank = vec![0usize; n];
    for (r, &v) in finish.iter().enumerate() {
        finish_rank[v] = r;
    }
    // Edges without cycles: the destination node finishes before the source one.
    let dag: Vec<(usize, usize)> = arcs.iter().copied().filter(|&(a, b)| finish_rank[b] < finish_rank[a]).collect();
    let mut incoming: Vec<Vec<usize>> = vec![vec![]; n];
    let mut outgoing_dag: Vec<Vec<usize>> = vec![vec![]; n];
    for &(a, b) in &dag {
        outgoing_dag[a].push(b);
        incoming[b].push(a);
    }

    // Column = depth (longest path from a source), in topological order.
    let mut layer = vec![0usize; n];
    for &v in finish.iter().rev() {
        for &w in &outgoing_dag[v] {
            layer[w] = layer[w].max(layer[v] + 1);
        }
    }
    let nb = layer.iter().copied().max().unwrap_or(0) + 1;
    let mut layers: Vec<Vec<usize>> = vec![vec![]; nb];
    for v in 0..n {
        layers[layer[v]].push(v);
    }
    let mut rank = vec![0usize; n];
    restore_ranks(&layers, &mut rank);

    // Order within each column: barycenters of the neighbors in the adjacent column, back and forth.
    let mut best = layers.clone();
    let mut best_crossings = crossings(&rank, &layer, &dag);
    for sweep in 0..SWEEPS {
        let forward = sweep % 2 == 0;
        let columns: Vec<usize> = if forward { (1..nb).collect() } else { (0..nb - 1).rev().collect() };
        for l in columns {
            let (neighbors, target) = if forward { (&incoming, l - 1) } else { (&outgoing_dag, l + 1) };
            let mut keys: Vec<(f32, usize)> = layers[l]
                .iter()
                .map(|&v| {
                    let near: Vec<usize> = neighbors[v].iter().filter(|&&u| layer[u] == target).map(|&u| rank[u]).collect();
                    let key = if near.is_empty() { rank[v] as f32 } else { near.iter().sum::<usize>() as f32 / near.len() as f32 };
                    (key, v)
                })
                .collect();
            keys.sort_by(|a, b| a.0.total_cmp(&b.0));
            layers[l] = keys.into_iter().map(|(_, v)| v).collect();
            restore_ranks(&layers, &mut rank);
        }
        let c = crossings(&rank, &layer, &dag);
        if c < best_crossings {
            best_crossings = c;
            best = layers.clone();
        }
    }
    let layers = best;

    // Coordinates: columns side by side (width of the widest), nodes stacked and centered.
    let minx = ids.iter().filter_map(|id| g.node(*id)).map(|n| n.position[0]).fold(f32::INFINITY, f32::min);
    let miny = ids.iter().filter_map(|id| g.node(*id)).map(|n| n.position[1]).fold(f32::INFINITY, f32::min);
    let sizes: Vec<[f32; 2]> = ids.iter().map(|id| estimated_size(g, *id)).collect();
    let heights: Vec<f32> = layers
        .iter()
        .map(|col| col.iter().map(|&v| sizes[v][1]).sum::<f32>() + ROW_GAP * col.len().saturating_sub(1) as f32)
        .collect();
    let top = heights.iter().copied().fold(0.0, f32::max);
    let mut pos = vec![[0.0f32; 2]; n];
    let mut x = minx;
    for (l, col) in layers.iter().enumerate() {
        let mut y = miny + (top - heights[l]) / 2.0;
        let mut width = 0.0f32;
        for &v in col {
            pos[v] = [x, y];
            y += sizes[v][1] + ROW_GAP;
            width = width.max(sizes[v][0]);
        }
        x += width + COLUMN_GAP;
    }
    ids.iter().enumerate().map(|(i, id)| (*id, pos[i])).collect()
}

/// Copies the rank (position within the column) of each node.
fn restore_ranks(layers: &[Vec<usize>], rank: &mut [usize]) {
    for col in layers {
        for (r, &v) in col.iter().enumerate() {
            rank[v] = r;
        }
    }
}

/// Number of crossings between wires of adjacent columns (edges of the acyclic graph only).
fn crossings(rank: &[usize], layer: &[usize], dag: &[(usize, usize)]) -> usize {
    let arcs: Vec<(usize, usize)> = dag.iter().copied().filter(|&(a, b)| layer[b] == layer[a] + 1).collect();
    let mut total = 0;
    for (i, &(a1, b1)) in arcs.iter().enumerate() {
        for &(a2, b2) in &arcs[i + 1..] {
            if layer[a1] != layer[a2] {
                continue;
            }
            let (da, db) = (rank[a1].cmp(&rank[a2]), rank[b1].cmp(&rank[b2]));
            if da != db && da != std::cmp::Ordering::Equal && db != std::cmp::Ordering::Equal {
                total += 1;
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_node(g: &mut Graph, kind: &str, position: [f32; 2]) -> NodeId {
        g.apply(Command::AddNode { kind: kind.into(), position, name: None }).unwrap().created.unwrap()
    }

    /// Rectangles (corner, size) of all the nodes of the root level, after applying the arrangement.
    fn rects_after(g: &mut Graph, cmd: Command) -> Vec<(NodeId, [f32; 2], [f32; 2])> {
        g.apply(cmd).unwrap();
        g.nodes()
            .filter(|n| n.parent.is_none())
            .map(|n| (n.id, n.position, estimated_size(g, n.id)))
            .collect()
    }

    /// True if two rectangles overlap (touching edges do not count).
    fn overlap(a: ([f32; 2], [f32; 2]), b: ([f32; 2], [f32; 2])) -> bool {
        let (pa, ta) = a;
        let (pb, tb) = b;
        pa[0] < pb[0] + tb[0] && pb[0] < pa[0] + ta[0] && pa[1] < pb[1] + tb[1] && pb[1] < pa[1] + ta[1]
    }

    fn assert_no_overlap(rects: &[(NodeId, [f32; 2], [f32; 2])]) {
        for (i, a) in rects.iter().enumerate() {
            for b in &rects[i + 1..] {
                assert!(!overlap((a.1, a.2), (b.1, b.2)), "{:?} et {:?} se recouvrent", a.0, b.0);
            }
        }
    }

    #[test]
    fn chain_is_arranged_left_to_right_without_overlap() {
        let mut g = Graph::default();
        // Three nodes stacked at the same place: the arrangement must spread them over columns.
        let a = add_node(&mut g, "texture.color", [0.0, 0.0]);
        let b = add_node(&mut g, "texture.mix", [0.0, 0.0]);
        let c = add_node(&mut g, "output.screen", [0.0, 0.0]);
        g.apply(Command::Connect { from: (a, "output".into()), to: (b, "a".into()) }).unwrap();
        g.apply(Command::Connect { from: (b, "output".into()), to: (c, "input".into()) }).unwrap();
        let cmd = arrange(&g, None, None);
        let rects = rects_after(&mut g, cmd);
        assert_no_overlap(&rects);
        let x = |id: NodeId| rects.iter().find(|r| r.0 == id).unwrap().1[0];
        assert!(x(a) < x(b) && x(b) < x(c), "le flux doit aller de gauche à droite");
    }

    #[test]
    fn a_fork_is_arranged_without_overlap() {
        // A source feeds two mixes, themselves linked to the output: same column for the two
        // branches, the output to the right of all.
        let mut g = Graph::default();
        let a = add_node(&mut g, "texture.color", [0.0, 0.0]);
        let b = add_node(&mut g, "texture.mix", [0.0, 0.0]);
        let c = add_node(&mut g, "texture.mix", [0.0, 0.0]);
        let s = add_node(&mut g, "output.screen", [0.0, 0.0]);
        g.apply(Command::Connect { from: (a, "output".into()), to: (b, "a".into()) }).unwrap();
        g.apply(Command::Connect { from: (a, "output".into()), to: (c, "a".into()) }).unwrap();
        g.apply(Command::Connect { from: (b, "output".into()), to: (s, "input".into()) }).unwrap();
        let cmd = arrange(&g, None, None);
        let rects = rects_after(&mut g, cmd);
        assert_no_overlap(&rects);
        let x = |id: NodeId| rects.iter().find(|r| r.0 == id).unwrap().1[0];
        assert!(x(a) < x(b) && x(b) < x(s) && x(c) < x(s));
        assert_eq!(x(b), x(c), "les deux branches sont dans la même colonne");
    }

    #[test]
    fn arranging_no_node_creates_no_undo_step() {
        // Ctrl+R with a selection outside the current level: the batch of moves is empty.
        let mut g = Graph::default();
        let a = add_node(&mut g, "texture.color", [0.0, 0.0]);
        let mut h = crate::History::new(g);
        let cmd = arrange(h.graph(), None, Some(&[]));
        h.apply(cmd).unwrap();
        assert!(!h.can_undo(), "un rangement vide n'a rien à annuler");
        assert!(h.graph().node(a).is_some());
    }

    #[test]
    fn an_arrangement_undoes_in_a_single_step() {
        let mut g = Graph::default();
        let a = add_node(&mut g, "texture.color", [0.0, 0.0]);
        let b = add_node(&mut g, "output.screen", [0.0, 0.0]);
        g.apply(Command::Connect { from: (a, "output".into()), to: (b, "input".into()) }).unwrap();
        let before = g.clone();
        let cmd = arrange(&g, None, None);
        let applied = g.apply(cmd).unwrap();
        g.apply(applied.inverse).unwrap();
        assert_eq!(g, before);
    }

    /// The v3 example and the test projects: after arranging all levels, no node overlaps.
    #[test]
    fn v3_projects_have_no_overlap_after_arranging() {
        let dirs = [concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/v3"), concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures")];
        let mut found = 0;
        for input in dirs.iter().flat_map(|dir| std::fs::read_dir(dir).unwrap()) {
            let path = input.unwrap().path();
            if path.extension().is_none_or(|e| e != "projekt") {
                continue;
            }
            found += 1;
            let mut g = Graph::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let cmd = arrange_all_levels(&g);
            g.apply(cmd).unwrap();
            let levels: Vec<Option<NodeId>> = std::iter::once(None).chain(g.nodes().filter(|n| g.is_component(n.id)).map(|n| Some(n.id))).collect();
            for level in levels {
                let rects: Vec<(NodeId, [f32; 2], [f32; 2])> =
                    g.children(level).map(|n| (n.id, n.position, estimated_size(&g, n.id))).collect();
                assert_no_overlap(&rects);
            }
        }
        assert!(found >= 5, "v3 projects not found in {dirs:?}");
    }
}

#[cfg(test)]
mod tests_estimate {
    use super::*;

    /// Heights drawn by the editor (graph units, measured with the GUI test bench on the
    /// fixtures, costs shown): the estimate must cover each of them, otherwise arranged nodes
    /// overlap on screen. Not covered: the temporary alert of an audio analysis that hears no
    /// sound (a few lines of warning under its curves).
    #[test]
    fn estimate_covers_the_drawn_heights() {
        let measured: [(&str, &str, f32); 13] = [
            ("tests/fixtures/soleil.projekt", "Transport Ableton", 189.4),
            ("tests/fixtures/soleil.projekt", "Caméra orbitale", 205.8),
            ("tests/fixtures/soleil.projekt", "Source (Soleil ou repli)", 218.5),
            ("tests/fixtures/soleil.projekt", "Couleurs du Soleil", 241.2),
            ("tests/fixtures/soleil.projekt", "Soleil en relief 3D", 284.5),
            ("tests/fixtures/soleil.projekt", "Datamosh (attaques de basses)", 262.8),
            ("tests/fixtures/soleil.projekt", "Particules des zones brillantes", 262.8),
            ("tests/fixtures/soleil.projekt", "Relief et lignes", 220.2),
            ("tests/fixtures/soleil.projekt", "Sortie", 182.8),
            ("tests/fixtures/pendules-ableton.projekt", "Orbites pendules", 348.8),
            ("tests/fixtures/pendules-ableton.projekt", "Atténuation de la traînée", 262.8),
            ("tests/fixtures/pendules-ableton.projekt", "Macros du slot 1", 205.8),
            ("examples/v3/demo.projekt", "Ondes", 263.5),
        ];
        for (file, name, drawn) in measured {
            let path = format!("{}/../../{file}", env!("CARGO_MANIFEST_DIR"));
            let g = Graph::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let n = g.nodes().find(|n| n.name == name).unwrap_or_else(|| panic!("{name} not in {file}"));
            let estimate = estimated_size(&g, n.id)[1];
            assert!(estimate >= drawn, "{name}: estimated {estimate}, drawn {drawn}");
        }
    }
}
