//! Multi-projector assistant: splits one big texture over `n` side-by-side projectors with an
//! overlap, as a chain `crop -> edge blend -> grid warp -> screen` per projector, grouped into
//! one component. The split is a pure function ([`slices`]); [`build`] turns it into a single
//! batch of [`Command`]s (one undo step).

use projekt_i18n::t;

use crate::{Command, Graph, NodeId, ParamValue, PortType};

/// Smallest and largest number of projectors.
pub const MIN_PROJECTORS: usize = 2;
pub const MAX_PROJECTORS: usize = 8;
/// Largest overlap (an edge blend ramp is at most half of its image).
pub const MAX_OVERLAP: f32 = 0.5;
/// Default overlap, as a fraction of a projector image.
pub const DEFAULT_OVERLAP: f32 = 0.15;

/// Direction in which the projectors are laid side by side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    #[default]
    Horizontal,
    Vertical,
}

impl Orientation {
    /// Parses `horizontal` / `vertical`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "horizontal" => Some(Self::Horizontal),
            "vertical" => Some(Self::Vertical),
            _ => None,
        }
    }
}

/// Part of the big image shown by one projector. Both arrays are `[left, right, top, bottom]`:
/// `crop` is the fraction removed from each side of the big image (`texture.crop`), `blend` the
/// width of the fade ramp as a fraction of the projector image (`texture.edge_blend`), only
/// on the inner sides.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slice {
    pub crop: [f32; 4],
    pub blend: [f32; 4],
}

/// Splits the image over `n` projectors. `overlap` is the fraction of a projector image shared
/// with its neighbour. Each tile spans `w = 1 / (n - (n - 1) * overlap)` of the image and the
/// tiles are `w * (1 - overlap)` apart, so the first starts at 0, the last ends at 1 and the
/// whole image is covered exactly.
pub fn slices(n: usize, overlap: f32, orientation: Orientation) -> Result<Vec<Slice>, String> {
    if !(MIN_PROJECTORS..=MAX_PROJECTORS).contains(&n) {
        return Err(format!("projector count must be between {MIN_PROJECTORS} and {MAX_PROJECTORS} (got {n})"));
    }
    if !(0.0..=MAX_OVERLAP).contains(&overlap) {
        return Err(format!("overlap must be between 0 and {MAX_OVERLAP} (got {overlap})"));
    }
    let count = n as f32;
    let width = 1.0 / (count - (count - 1.0) * overlap);
    let step = width * (1.0 - overlap);
    Ok((0..n)
        .map(|i| {
            let start = if i == 0 { 0.0 } else { step * i as f32 };
            let end = if i == n - 1 { 1.0 } else { start + width };
            let (before, after) = (start, 1.0 - end);
            let (first, last) = (if i > 0 { overlap } else { 0.0 }, if i + 1 < n { overlap } else { 0.0 });
            match orientation {
                Orientation::Horizontal => Slice { crop: [before, after, 0.0, 0.0], blend: [first, last, 0.0, 0.0] },
                Orientation::Vertical => Slice { crop: [0.0, 0.0, before, after], blend: [0.0, 0.0, first, last] },
            }
        })
        .collect())
}

/// Request of the assistant.
#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub orientation: Orientation,
    pub overlap: f32,
    /// Output screen of each projector (its length is the number of projectors).
    pub screens: Vec<i32>,
}

const SIDES: [&str; 4] = ["left", "right", "top", "bottom"];

/// Batch that builds the whole chain from the texture node `source`, grouped into a
/// "Projectors" component (the component is the `created` node of the applied batch).
pub fn build(graph: &Graph, source: NodeId, spec: &Spec) -> Result<Command, String> {
    let node = graph.node(source).ok_or_else(|| format!("unknown node {}", source.0))?;
    let out = graph
        .outputs_of(source)
        .into_iter()
        .find(|p| p.type_ == PortType::Texture)
        .ok_or_else(|| format!("node {} has no texture output", source.0))?;
    let tiles = slices(spec.screens.len(), spec.overlap, spec.orientation)?;
    let origin = node.position;
    let parent = node.parent;

    let mut cmds = Vec::new();
    let mut ids = Vec::new();
    let mut next = graph.next_node_id().0;
    let mut add = |cmds: &mut Vec<Command>, kind: &str, position: [f32; 2], name: String, params: Vec<(&str, ParamValue)>| {
        let id = NodeId(next);
        next += 1;
        cmds.push(Command::AddNode { kind: kind.into(), position, name: Some(name) });
        for (param, value) in params {
            cmds.push(Command::SetParam { node: id, param: param.into(), value });
        }
        ids.push(id);
        id
    };
    let sides = |values: [f32; 4]| SIDES.iter().zip(values).map(|(s, v)| (*s, ParamValue::Float(v))).collect::<Vec<_>>();
    let mut chains = Vec::new();
    for (i, (tile, screen)) in tiles.iter().zip(&spec.screens).enumerate() {
        let n = i + 1;
        let y = origin[1] + 200.0 * i as f32;
        let x = origin[0] + 320.0;
        let crop = add(&mut cmds, "texture.crop", [x, y], t!("projectors.crop_name", n = n), sides(tile.crop));
        let blend = add(&mut cmds, "texture.edge_blend", [x + 280.0, y], t!("projectors.blend_name", n = n), sides(tile.blend));
        let warp = add(&mut cmds, "texture.grid_warp", [x + 560.0, y], t!("projectors.warp_name", n = n), vec![]);
        let screen = add(
            &mut cmds,
            "output.screen",
            [x + 840.0, y],
            t!("projectors.screen_name", n = n),
            vec![("screen", ParamValue::Int(*screen))],
        );
        chains.push([crop, blend, warp, screen]);
    }
    if parent.is_some() {
        cmds.push(Command::Reparent { nodes: ids.clone(), parent });
    }
    let link = |from: NodeId, from_port: &str, to: NodeId| Command::Connect { from: (from, from_port.into()), to: (to, "input".into()) };
    for [crop, blend, warp, screen] in &chains {
        cmds.push(link(source, &out.name, *crop));
        cmds.push(link(*crop, "output", *blend));
        cmds.push(link(*blend, "output", *warp));
        cmds.push(link(*warp, "output", *screen));
    }
    cmds.push(Command::Group { nodes: ids, name: Some(t!("projectors.component_name")) });
    Ok(Command::Batch(cmds))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::History;

    const EPS: f32 = 1e-5;

    /// Interval `[start, end]` of a tile along the split axis.
    fn span(s: &Slice, o: Orientation) -> (f32, f32) {
        let c = match o {
            Orientation::Horizontal => [s.crop[0], s.crop[1]],
            Orientation::Vertical => [s.crop[2], s.crop[3]],
        };
        (c[0], 1.0 - c[1])
    }

    fn check(n: usize, overlap: f32, o: Orientation) {
        let tiles = slices(n, overlap, o).unwrap();
        assert_eq!(tiles.len(), n);
        let spans: Vec<_> = tiles.iter().map(|t| span(t, o)).collect();
        assert!(spans[0].0.abs() < EPS, "first tile starts at 0");
        assert!((spans[n - 1].1 - 1.0).abs() < EPS, "last tile ends at 1");
        let width = spans[0].1 - spans[0].0;
        for (i, s) in spans.iter().enumerate() {
            assert!((s.1 - s.0 - width).abs() < EPS, "equal widths");
            if i + 1 < n {
                // The neighbour overlaps by `overlap` of a tile, and the fade matches it.
                let shared = s.1 - spans[i + 1].0;
                assert!((shared - overlap * width).abs() < EPS, "tile {i}: shared {shared}");
                assert!(shared >= -EPS, "no gap");
            }
        }
        // Blend only on inner sides, matching the overlap.
        let axis = |s: &Slice| match o {
            Orientation::Horizontal => [s.blend[0], s.blend[1]],
            Orientation::Vertical => [s.blend[2], s.blend[3]],
        };
        for (i, t) in tiles.iter().enumerate() {
            let [a, b] = axis(t);
            assert!((a - if i == 0 { 0.0 } else { overlap }).abs() < EPS);
            assert!((b - if i == n - 1 { 0.0 } else { overlap }).abs() < EPS);
        }
        // Total coverage: tile widths minus overlaps equals the image.
        let total = n as f32 * width - (n - 1) as f32 * overlap * width;
        assert!((total - 1.0).abs() < EPS);
    }

    #[test]
    fn slices_cover_the_image_exactly() {
        for n in [2, 3, 4, 8] {
            for overlap in [0.0, 0.15, 0.5] {
                check(n, overlap, Orientation::Horizontal);
                check(n, overlap, Orientation::Vertical);
            }
        }
    }

    #[test]
    fn two_projectors_without_overlap_are_halves() {
        let t = slices(2, 0.0, Orientation::Horizontal).unwrap();
        assert_eq!(t[0].crop, [0.0, 0.5, 0.0, 0.0]);
        assert_eq!(t[1].crop, [0.5, 0.0, 0.0, 0.0]);
        assert_eq!(t[0].blend, [0.0; 4]);
    }

    #[test]
    fn invalid_requests_are_refused() {
        assert!(slices(1, 0.1, Orientation::Horizontal).is_err());
        assert!(slices(9, 0.1, Orientation::Horizontal).is_err());
        assert!(slices(2, -0.1, Orientation::Horizontal).is_err());
        assert!(slices(2, 0.6, Orientation::Horizontal).is_err());
    }

    #[test]
    fn the_chain_is_built_in_one_undo_step() {
        let mut h = History::new(Graph::new());
        let src = h.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        let before = h.graph().nodes().count();
        let spec = Spec { orientation: Orientation::Horizontal, overlap: 0.15, screens: vec![1, 2, 3] };
        let cmd = build(h.graph(), src, &spec).unwrap();
        let comp = h.apply(cmd).unwrap().created.unwrap();
        let g = h.graph();
        assert!(g.is_component(comp));
        let inside: Vec<_> = g.nodes().filter(|n| n.parent == Some(comp)).collect();
        assert_eq!(inside.iter().filter(|n| n.kind == "output.screen").count(), 3);
        assert_eq!(inside.iter().filter(|n| n.kind == "texture.crop").count(), 3);
        assert!(inside.iter().any(|n| n.name == t!("projectors.screen_name", n = 2)));
        assert_eq!(g.node(src).unwrap().parent, None);
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), before);
    }

    #[test]
    fn a_source_inside_a_component_keeps_the_chain_at_its_level() {
        let mut h = History::new(Graph::new());
        let src = h.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        let outer = h.apply(Command::Group { nodes: vec![src], name: None }).unwrap().created.unwrap();
        let spec = Spec { orientation: Orientation::Vertical, overlap: 0.0, screens: vec![0, 0] };
        let cmd = build(h.graph(), src, &spec).unwrap();
        let comp = h.apply(cmd).unwrap().created.unwrap();
        assert_eq!(h.graph().parent_of(comp), Some(outer));
    }

    #[test]
    fn the_example_project_loads() {
        let g = Graph::from_json(include_str!("../../../examples/v3/multi-projecteurs.projekt")).unwrap();
        assert_eq!(g.nodes().filter(|n| n.kind == "output.screen").count(), 2);
        assert_eq!(g.nodes().filter(|n| n.kind == "texture.edge_blend").count(), 2);
    }
}
