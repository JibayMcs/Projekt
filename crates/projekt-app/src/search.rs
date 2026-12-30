//! Node type search when adding (Tab, Shift+A) and insertion on a link.
//! Pure logic, no window.

use projekt_graph::{Command, Graph, Link, Node, NodeId, NodeKindDef, registry};

/// Lowercase without accents: the accented and plain spellings of a word match.
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' | 'ä' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Score of `text` for `request` (already folded): `None` if there is no match.
/// A substring beats a series of scattered letters; the start of the text or of a
/// word is favored; a scattered series is penalized by its gaps.
fn note(request: &str, text: &str) -> Option<i32> {
    let t = fold(text);
    if let Some(i) = t.find(request) {
        let word_start = i == 0 || !t[..i].chars().next_back().is_some_and(char::is_alphanumeric);
        let exact = t == request;
        return Some(1000 + if exact { 500 } else { 0 } + if word_start { 200 } else { 0 } - i as i32);
    }
    let letters: Vec<char> = t.chars().collect();
    let mut pos = 0;
    let (mut holes, mut last) = (0i32, None::<usize>);
    for q in request.chars() {
        let i = letters[pos..].iter().position(|c| *c == q)? + pos;
        if let Some(d) = last {
            holes += (i - d - 1) as i32;
        }
        last = Some(i);
        pos = i + 1;
    }
    Some((500 - holes * 10 - last.unwrap_or(0) as i32).max(1))
}

/// Search keywords of a node type (`node.<id>.keywords` in the catalog, optional): words a
/// user may type that are neither in the label nor in the identifier ("export" for the video
/// file output).
fn keywords(id: &str) -> Option<String> {
    let key = format!("node.{id}.keywords");
    projekt_i18n::has(&key).then(|| projekt_i18n::raw(&key).into_owned())
}

/// Node types matching `request`, from the most to the least relevant (label,
/// then identifier, then keywords and category). Empty request: all, in registry order.
pub fn search<'a>(request: &str, defs: impl Iterator<Item = &'a NodeKindDef>) -> Vec<&'a NodeKindDef> {
    let q = fold(request.trim());
    if q.is_empty() {
        return defs.collect();
    }
    let mut v: Vec<(i32, bool, &NodeKindDef)> = defs
        .filter_map(|d| {
            let words = keywords(&d.id).unwrap_or_default();
            let whole = [d.label.as_str(), d.id.as_str(), words.as_str(), d.category.as_str()].iter().any(|t| fold(t).contains(&q));
            let n = [note(&q, &d.label).map(|n| n * 3), note(&q, &d.id).map(|n| n * 2), note(&q, &words), note(&q, &d.category)];
            n.into_iter().flatten().max().map(|n| (n, whole, d))
        })
        .collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.0));
    // As soon as the request is found as a whole somewhere, the scattered matches are noise
    // ("ableton" would also list "Tempo" or "Script"): only the whole matches are kept.
    if v.iter().any(|(_, whole, _)| *whole) {
        v.retain(|(_, whole, _)| *whole);
    }
    v.into_iter().map(|(_, _, d)| d).collect()
}

/// Estimated width of a node and estimated height of its ports row, in the graph
/// frame: the editor does not give the real position of the ports to the graph.
const WIDTH_NODE: f32 = 190.0;
const HEIGHT_PORT: f32 = 40.0;

fn distance_segment(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (abx, aby) = (b[0] - a[0], b[1] - a[1]);
    let length2 = abx * abx + aby * aby;
    let t = if length2 <= f32::EPSILON { 0.0 } else { (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / length2).clamp(0.0, 1.0) };
    ((p[0] - (a[0] + t * abx)).powi(2) + (p[1] - (a[1] + t * aby)).powi(2)).sqrt()
}

/// Link closest to the point `p` (graph frame) within `tolerance`, based on the
/// estimated position of its ends. Only root links are considered.
pub fn link_under_point(g: &Graph, p: [f32; 2], tolerance: f32) -> Option<Link> {
    link_under_point_in(g, p, tolerance, None)
}

/// Like [`link_under_point`], among the links of the component `level` (root if `None`).
pub fn link_under_point_in(g: &Graph, p: [f32; 2], tolerance: f32, level: Option<projekt_graph::NodeId>) -> Option<Link> {
    g.links()
        .filter(|l| g.parent_of(l.from.node) == level)
        .filter_map(|l| {
            let a = g.node(l.from.node)?.position;
            let b = g.node(l.to.node)?.position;
            let d = distance_segment(p, [a[0] + WIDTH_NODE, a[1] + HEIGHT_PORT], [b[0], b[1] + HEIGHT_PORT]);
            (d <= tolerance).then_some((d, l))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, l)| l.clone())
}

/// Batch inserting a node of type `kind` in the middle of the link `l`: the link is replaced by
/// source -> new -> target (first port of the same type on each side). `None` if the type
/// has no compatible port; the graph rejects the batch if it creates a cycle.
pub fn command_insert_on_link(g: &Graph, kind: &str, position: [f32; 2], l: &Link) -> Option<(Command, NodeId)> {
    let def = registry().get(kind)?;
    let type_ = g.outputs_of(l.from.node).into_iter().find(|p| p.name == l.from.port)?.type_;
    let input = def.inputs.iter().find(|p| p.type_ == type_)?;
    let output = def.outputs.iter().find(|p| p.type_ == type_)?;
    let id = g.next_node_id();
    let node = Node {
        id,
        kind: kind.into(),
        name: def.label.clone(),
        position,
        params: def.params.iter().map(|p| (p.id.clone(), p.default.clone())).collect(),
        bindings: Default::default(),
        expressions: Default::default(),
        // Inserted at the level of the link (in the open component, if any).
        parent: g.parent_of(l.from.node),
        exposed: Default::default(),
        size: None,
    };
    let of = (l.from.node, l.from.port.clone());
    let to = (l.to.node, l.to.port.clone());
    Some((
        Command::Batch(vec![
            Command::Disconnect { from: of.clone(), to: to.clone() },
            Command::RestoreNode { node, links: vec![] },
            Command::Connect { from: of, to: (id, input.name.clone()) },
            Command::Connect { from: (id, output.name.clone()), to },
        ]),
        id,
    ))
}

#[cfg(test)]
mod tests {
    use projekt_graph::History;

    use super::*;
    use crate::sync::{apply, command_connect};

    fn ids(request: &str) -> Vec<String> {
        search(request, registry().list()).into_iter().map(|d| d.id.clone()).collect()
    }

    #[test]
    fn empty_request_returns_the_whole_registry() {
        assert_eq!(ids("").len(), registry().list().count());
        assert_eq!(ids("   ").len(), registry().list().count());
    }

    #[test]
    fn the_filter_is_approximate_and_ignores_accents_and_case() {
        assert!(ids("bruit")[0].ends_with(".noise"));
        assert_eq!(ids("BRUIT")[0], ids("bruit")[0]);
        assert_eq!(ids("texture bruit").first(), None);
        assert_eq!(ids("texture.noise")[0], "texture.noise");
        // Scattered letters: "tno" finds texture.noise.
        assert!(ids("tno").contains(&"texture.noise".to_string()));
        // Accents: "degrade" finds the accented gradient label.
        assert!(ids("degrade").contains(&"texture.gradient".to_string()));
        assert!(ids("zzzzqq").is_empty());
    }

    #[test]
    fn the_filter_covers_the_identifier_and_the_category() {
        assert!(ids("texture.mix").contains(&"texture.mix".to_string()));
        let channels = ids("canaux");
        assert!(!channels.is_empty());
        assert!(channels.iter().any(|i| i.starts_with("channels.")));
    }

    #[test]
    fn the_filter_covers_the_keywords() {
        for request in ["export", "enregistrer", "record", "mp4"] {
            assert_eq!(ids(request).first().map(String::as_str), Some("output.file"), "{request}");
        }
        assert!(ids("projecteur").contains(&"output.screen".to_string()));
        assert!(ids("obs").contains(&"output.v4l2loopback".to_string()));
    }

    #[test]
    fn an_exact_label_comes_before_a_scattered_match() {
        let r = ids("mix");
        assert_eq!(r[0], "texture.mix");
    }

    fn add(h: &mut History, kind: &str, x: f32) -> NodeId {
        apply(h, Command::AddNode { kind: kind.into(), position: [x, 0.0], name: None }, None).unwrap().unwrap()
    }

    #[test]
    fn inserting_on_a_link_is_a_single_step() {
        let mut h = History::new(Graph::new());
        let b = add(&mut h, "texture.noise", 0.0);
        let s = add(&mut h, "output.screen", 600.0);
        let c = command_connect(h.graph(), (b, "output"), (s, "input"));
        apply(&mut h, c, None).unwrap();

        // A point on the link (between the two estimated ends) finds it, a distant point does not.
        let l = link_under_point(h.graph(), [400.0, 40.0], 12.0).unwrap();
        assert_eq!((l.from.node, l.to.node), (b, s));
        assert!(link_under_point(h.graph(), [400.0, 300.0], 12.0).is_none());

        let (cmd, new) = command_insert_on_link(h.graph(), "texture.levels", [300.0, 0.0], &l).unwrap();
        apply(&mut h, cmd, None).unwrap();
        assert_eq!(h.graph().links().count(), 2);
        assert!(h.graph().links().any(|l| l.from.node == b && l.to.node == new));
        assert!(h.graph().links().any(|l| l.from.node == new && l.to.node == s));
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), 2);
        assert!(h.graph().links().any(|l| l.from.node == b && l.to.node == s));
    }

    #[test]
    fn a_type_without_a_compatible_port_is_not_inserted() {
        let mut h = History::new(Graph::new());
        let b = add(&mut h, "texture.noise", 0.0);
        let s = add(&mut h, "output.screen", 600.0);
        let c = command_connect(h.graph(), (b, "output"), (s, "input"));
        apply(&mut h, c, None).unwrap();
        let l = h.graph().links().next().unwrap().clone();
        assert!(command_insert_on_link(h.graph(), "value.lfo", [0.0, 0.0], &l).is_none());
    }
}
