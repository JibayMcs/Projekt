//! Replicator: N copies of a template component, each with its index (TouchDesigner's
//! Replicator COMP).
//!
//! A `component.replicator` node designates a template, a component of the same level
//! (`template` parameter, a node id), and a number of copies (`copies`, 1 to [`MAX_COPIES`]).
//! The project file only holds the replicator and its template: the copies exist in the
//! flattened view the engine evaluates, [`Graph::expanded`], computed once per graph revision
//! and memorized. A graph without a replicator is its own flattened view (no copy, no cost).
//!
//! In the flattened view the replicator becomes a component that contains:
//! - the N copies of the template (all its content, internal links and bindings), each with its
//!   own nodes, hence its own engine states;
//! - one input per template input, fed to the same input of every copy;
//! - for each template output `o`, one output per copy (`o0`, `o1`...) and a merged output `o`:
//!   a grid layout of the copies for a texture (`texture.layout`, nested by groups of 16 beyond
//!   16 copies), a merge for a geometry (`geometry.merge`, nested by groups of 4), copy 0 for
//!   channels and values.
//!
//! In each copy, the `component.replicator_index` nodes get `index` (0 to N-1) and `count`
//! (N): bound to parameters, they make every copy different.
//!
//! Copies get synthetic ids (top bit set, see [`is_synthetic`]) derived from the replicator,
//! the copy index and the copied node: they stay the same from one revision to the next, so the
//! engine keeps their caches and states when a parameter or `copies` changes.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use crate::component::{KIND_COMPONENT, KIND_INPUT, KIND_OUTPUT, PARAM_TYPE, PORT_INNER_INPUT, PORT_INNER_OUTPUT};
use crate::{Graph, Link, Node, NodeId, ParamValue, PortDef, PortRef, PortType, hash_params, registry};

/// Kind of a replicator.
pub const KIND_REPLICATOR: &str = "component.replicator";
/// Kind of the node that publishes the index of the copy, inside a template.
pub const KIND_INDEX: &str = "component.replicator_index";
/// Replicator parameter: id of the template component (0 = none).
pub const PARAM_TEMPLATE: &str = "template";
/// Replicator parameter: number of copies.
pub const PARAM_COPIES: &str = "copies";
/// Index node parameter: index of the copy.
pub const PARAM_INDEX: &str = "index";
/// Index node parameter: number of copies.
pub const PARAM_COUNT: &str = "count";
/// Highest number of copies of a replicator: every copy is a whole subgraph evaluated each
/// frame, with its own textures.
pub const MAX_COPIES: u32 = 64;

/// Inputs of one `texture.layout` (the engine lays out the first 16 linked ones).
const LAYOUT_INPUTS: usize = 16;
/// Inputs of one `geometry.merge`.
const MERGE_INPUTS: [&str; 4] = ["a", "b", "c", "d"];
/// Top bit of the synthetic ids of the flattened view (real ids are a counter, far below).
const SYNTHETIC_BIT: u64 = 1 << 63;

/// What a synthetic node is, in its id derivation.
#[derive(Hash, Clone, Copy)]
enum Role {
    Copy,
    Input,
    Output,
    Merged,
    MergeNode,
}

/// True for a node that only exists in the flattened view (a copy, a port or a merge node of a
/// replicator).
pub fn is_synthetic(id: NodeId) -> bool {
    id.0 & SYNTHETIC_BIT != 0
}

/// Copy index written after a template output name in a per-copy output name (`out3`: 3).
/// Canonical writing only, below [`MAX_COPIES`].
fn copy_suffix(name: &str, output: &str) -> Option<u32> {
    let digits = name.strip_prefix(output)?;
    let i: u32 = digits.parse().ok().filter(|i| *i < MAX_COPIES)?;
    (i.to_string() == digits).then_some(i)
}

impl Graph {
    /// True if `id` is a replicator.
    pub fn is_replicator(&self, id: NodeId) -> bool {
        self.node(id).is_some_and(|n| n.kind == KIND_REPLICATOR)
    }

    /// Template of the replicator `r`: the component its `template` parameter designates, if
    /// it exists and is at the same level (`None` otherwise, the replicator then has no port).
    pub fn replicator_template(&self, r: NodeId) -> Option<NodeId> {
        let n = self.node(r).filter(|n| n.kind == KIND_REPLICATOR)?;
        let id = match n.params.get(PARAM_TEMPLATE) {
            Some(ParamValue::Int(v)) if *v > 0 => NodeId(*v as u64),
            _ => return None,
        };
        let t = self.node(id).filter(|t| t.kind == KIND_COMPONENT && t.parent == n.parent && t.id != r)?;
        Some(t.id)
    }

    /// Number of copies of the replicator `r` (1 to [`MAX_COPIES`]).
    pub fn replicator_copies(&self, r: NodeId) -> u32 {
        match self.node(r).and_then(|n| n.params.get(PARAM_COPIES)) {
            Some(ParamValue::Int(v)) => (*v).clamp(1, MAX_COPIES as i32) as u32,
            _ => 1,
        }
    }

    /// Components of the same level as `r` that can be its template.
    pub fn replicator_candidates(&self, r: NodeId) -> Vec<NodeId> {
        let Some(n) = self.node(r) else { return vec![] };
        self.children(n.parent).filter(|c| c.kind == KIND_COMPONENT).map(|c| c.id).collect()
    }

    /// Inputs of the replicator `r`: those of its template.
    pub(crate) fn replicator_inputs(&self, r: NodeId) -> Vec<PortDef> {
        self.replicator_template(r).map(|t| self.inputs_of(t)).unwrap_or_default()
    }

    /// Outputs of the replicator `r`: for each template output, the merged one then one per copy.
    pub(crate) fn replicator_outputs(&self, r: NodeId) -> Vec<PortDef> {
        let Some(t) = self.replicator_template(r) else { return vec![] };
        let outputs = self.outputs_of(t);
        let n = self.replicator_copies(r);
        let mut v = vec![];
        for o in &outputs {
            v.push(o.clone());
            for i in 0..n {
                let name = format!("{}{i}", o.name);
                // A template output of that very name wins (it is listed for itself).
                if !outputs.iter().any(|x| x.name == name) {
                    v.push(PortDef { name, type_: o.type_, optional: o.optional });
                }
            }
        }
        v
    }

    /// Type of the port `port` of the replicator `r`. A per-copy output exists up to
    /// [`MAX_COPIES`], beyond the current number of copies: a link to it survives a decrease of
    /// `copies` (it feeds nothing meanwhile) and comes back with an increase or an undo.
    pub(crate) fn replicator_port_type(&self, r: NodeId, port: &str, output: bool) -> Option<PortType> {
        let t = self.replicator_template(r)?;
        if !output {
            return self.inputs_of(t).into_iter().find(|p| p.name == port).map(|p| p.type_);
        }
        let outputs = self.outputs_of(t);
        if let Some(o) = outputs.iter().find(|o| o.name == port) {
            return Some(o.type_);
        }
        outputs
            .iter()
            .filter(|o| copy_suffix(port, &o.name).is_some())
            .max_by_key(|o| o.name.len())
            .map(|o| o.type_)
    }

    /// Flattened view of the graph for the engine: replicators instantiated (see the module
    /// documentation). The graph itself when it has no replicator. Computed at the first call
    /// after a change, then memorized until the next one.
    pub fn expanded(&self) -> &Graph {
        match self.expanded.get_or_init(|| self.expand().map(Arc::new)) {
            Some(g) => g,
            None => self,
        }
    }

    /// Flattened view, `None` if the graph has no replicator.
    fn expand(&self) -> Option<Graph> {
        let mut replicators: Vec<NodeId> = self.nodes.values().filter(|n| n.kind == KIND_REPLICATOR).map(|n| n.id).collect();
        if replicators.is_empty() {
            return None;
        }
        // Deepest first: a template may contain replicators, instantiated before it is copied.
        replicators.sort_by_key(|r| (Reverse(self.ancestors(self.parent_of(*r)).len()), *r));
        let mut w = self.clone();
        w.expanded = std::sync::OnceLock::new();
        // Index nodes whose index is already set by a deeper replicator.
        let mut indexed: BTreeSet<NodeId> = BTreeSet::new();
        for r in replicators {
            let template = self.replicator_template(r);
            w.instantiate(r, template, self.replicator_copies(r), &mut indexed);
        }
        let missing: Vec<NodeId> = w.nodes.keys().filter(|id| is_synthetic(**id) || self.is_replicator(**id)).copied().collect();
        for id in missing {
            let h = hash_params(&w.nodes[&id].params);
            w.params_hashes.insert(id, h);
        }
        // Already flat: its own flattened view.
        let _ = w.expanded.set(None);
        Some(w)
    }

    /// Synthetic id of a node of the flattened view, derived from what it is.
    fn synthetic_id(&self, r: NodeId, role: Role, i: u32, of: NodeId) -> NodeId {
        let mut h = DefaultHasher::new();
        (r, role, i, of).hash(&mut h);
        let mut id = NodeId(h.finish() | SYNTHETIC_BIT);
        while self.nodes.contains_key(&id) {
            id = NodeId(id.0.wrapping_add(1) | SYNTHETIC_BIT);
        }
        id
    }

    /// Adds a synthetic node of kind `kind` (default parameters, then `params`) in `parent`.
    fn add_synthetic(&mut self, id: NodeId, kind: &str, name: &str, parent: NodeId, params: &[(&str, ParamValue)]) {
        let mut values: BTreeMap<String, ParamValue> =
            registry().get(kind).map(|d| d.params.iter().map(|p| (p.id.clone(), p.default.clone())).collect()).unwrap_or_default();
        for (k, v) in params {
            values.insert((*k).to_string(), v.clone());
        }
        let node = Node {
            id,
            kind: kind.into(),
            name: name.into(),
            position: [0.0, 0.0],
            params: values,
            bindings: BTreeMap::new(),
            expressions: BTreeMap::new(),
            parent: Some(parent),
            exposed: BTreeMap::new(),
            size: None,
        };
        self.nodes.insert(id, node);
    }

    fn link(&mut self, from: PortRef, to: PortRef) {
        self.links.insert(Link { from, to });
    }

    /// Turns the replicator `r` of this (working) graph into a component holding `n` copies of
    /// `template`, its ports and its merge nodes.
    fn instantiate(&mut self, r: NodeId, template: Option<NodeId>, n: u32, indexed: &mut BTreeSet<NodeId>) {
        let Some(node) = self.nodes.get_mut(&r) else { return };
        node.kind = KIND_COMPONENT.into();
        node.params.clear();
        node.bindings.clear();
        node.expressions.clear();
        node.exposed.clear();
        let Some(t) = template else { return };
        let content: Vec<NodeId> =
            std::iter::once(t).chain(self.nodes.keys().copied().filter(|id| self.is_descendant(*id, t))).collect();
        let inside: BTreeSet<NodeId> = content.iter().copied().filter(|id| *id != t).collect();
        let links: Vec<Link> = self.links().filter(|l| inside.contains(&l.from.node) && inside.contains(&l.to.node)).cloned().collect();
        let mut copies = Vec::with_capacity(n as usize);
        for i in 0..n {
            let ids: BTreeMap<NodeId, NodeId> = content.iter().map(|id| (*id, self.synthetic_id(r, Role::Copy, i, *id))).collect();
            for id in &content {
                let mut copy = self.nodes[id].clone();
                copy.id = ids[id];
                copy.parent = if *id == t { Some(r) } else { copy.parent.and_then(|p| ids.get(&p).copied()) };
                for l in copy.bindings.values_mut() {
                    if let Some(s) = ids.get(&l.source) {
                        l.source = *s;
                    }
                }
                for s in copy.expressions.values_mut().flat_map(|e| e.sources.iter_mut().flatten()) {
                    if let Some(c) = ids.get(s) {
                        *s = *c;
                    }
                }
                for e in copy.exposed.values_mut() {
                    if let Some(x) = ids.get(&e.node) {
                        e.node = *x;
                    }
                }
                if copy.kind == KIND_INDEX {
                    // The nearest replicator sets the index: a deeper one already did.
                    if !indexed.contains(id) {
                        copy.params.insert(PARAM_INDEX.into(), ParamValue::Int(i as i32));
                        copy.params.insert(PARAM_COUNT.into(), ParamValue::Int(n as i32));
                    }
                    indexed.insert(copy.id);
                }
                self.nodes.insert(copy.id, copy);
            }
            for l in &links {
                self.link(PortRef { node: ids[&l.from.node], port: l.from.port.clone() }, PortRef { node: ids[&l.to.node], port: l.to.port.clone() });
            }
            copies.push(ids[&t]);
        }
        let ports: Vec<Node> = self.children(Some(t)).filter(|p| p.kind == KIND_INPUT || p.kind == KIND_OUTPUT).cloned().collect();
        let names: BTreeSet<String> = ports.iter().filter(|p| p.kind == KIND_OUTPUT).map(|p| p.name.clone()).collect();
        for p in ports {
            let type_ = p.params.get(PARAM_TYPE).cloned().unwrap_or(ParamValue::Int(0));
            if p.kind == KIND_INPUT {
                let id = self.synthetic_id(r, Role::Input, 0, p.id);
                self.add_synthetic(id, KIND_INPUT, &p.name, r, &[(PARAM_TYPE, type_)]);
                for c in &copies {
                    self.link(PortRef { node: id, port: PORT_INNER_INPUT.into() }, PortRef { node: *c, port: p.name.clone() });
                }
                continue;
            }
            let sources: Vec<PortRef> = copies.iter().map(|c| PortRef { node: *c, port: p.name.clone() }).collect();
            for (i, s) in sources.iter().enumerate() {
                let name = format!("{}{i}", p.name);
                if names.contains(&name) {
                    continue;
                }
                let id = self.synthetic_id(r, Role::Output, i as u32, p.id);
                self.add_synthetic(id, KIND_OUTPUT, &name, r, &[(PARAM_TYPE, type_.clone())]);
                self.link(s.clone(), PortRef { node: id, port: PORT_INNER_OUTPUT.into() });
            }
            let merged = match self.port_type(p.id) {
                PortType::Texture => self.merge_tree(r, p.id, sources, "texture.layout", LAYOUT_INPUTS, |k| format!("input{}", k + 1)),
                PortType::Geometry => {
                    self.merge_tree(r, p.id, sources, "geometry.merge", MERGE_INPUTS.len(), |k| MERGE_INPUTS[k].to_string())
                }
                PortType::Channels | PortType::Value => sources.into_iter().next(),
            };
            let id = self.synthetic_id(r, Role::Merged, 0, p.id);
            self.add_synthetic(id, KIND_OUTPUT, &p.name, r, &[(PARAM_TYPE, type_)]);
            if let Some(m) = merged {
                self.link(m, PortRef { node: id, port: PORT_INNER_OUTPUT.into() });
            }
        }
    }

    /// Joins `sources` with nodes of kind `kind` (`width` inputs each, named by `port`), level
    /// by level until one output is left. A single source is returned as it is.
    fn merge_tree(
        &mut self,
        r: NodeId,
        output: NodeId,
        mut sources: Vec<PortRef>,
        kind: &str,
        width: usize,
        port: impl Fn(usize) -> String,
    ) -> Option<PortRef> {
        let mut level = 0u32;
        while sources.len() > 1 {
            let mut next = vec![];
            for (k, group) in sources.chunks(width).enumerate() {
                let id = self.synthetic_id(r, Role::MergeNode, level * 1000 + k as u32, output);
                self.add_synthetic(id, kind, kind, r, &[]);
                for (j, s) in group.iter().enumerate() {
                    self.link(s.clone(), PortRef { node: id, port: port(j) });
                }
                next.push(PortRef { node: id, port: "output".into() });
            }
            sources = next;
            level += 1;
        }
        sources.into_iter().next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, History};

    fn add(h: &mut History, kind: &str) -> NodeId {
        h.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap()
    }

    fn set(h: &mut History, node: NodeId, param: &str, value: ParamValue) {
        h.apply(Command::SetParam { node, param: param.into(), value }).unwrap();
    }

    /// Adds an output port named `name` of type `type_` in the component `c`.
    fn port(h: &mut History, c: NodeId, name: &str, type_: PortType) -> NodeId {
        let cmd = h.graph().add_command(KIND_OUTPUT, [0.0, 0.0], Some(c)).unwrap();
        let Command::RestoreNode { node, .. } = &cmd else { panic!("a port is restored") };
        let id = node.id;
        h.apply(cmd).unwrap();
        set(h, id, PARAM_TYPE, ParamValue::Int(crate::component::int_of_type(type_)));
        h.apply(Command::RenameNode { node: id, name: name.into() }).unwrap();
        id
    }

    /// A template component with an index node bound to a color, a texture output `image`
    /// and a channels output `values`; a replicator of `copies` copies; an output screen fed
    /// by the merged image. Returns (history, template, replicator, index node, screen).
    fn example(copies: i32) -> (History, NodeId, NodeId, NodeId, NodeId) {
        let mut h = History::new(Graph::new());
        let color = add(&mut h, "texture.color");
        let index = add(&mut h, "component.replicator_index");
        h.apply(Command::BindParam { node: color, param: "color.r".into(), binding: crate::Binding::new(index, "fraction") }).unwrap();
        let t = h.apply(Command::Group { nodes: vec![color, index], name: Some("Model".into()) }).unwrap().created.unwrap();
        // Ports: one texture output fed by the color, one channels output fed by the index.
        let image = port(&mut h, t, "image", PortType::Texture);
        h.apply(Command::Connect { from: (color, "output".into()), to: (image, PORT_INNER_OUTPUT.into()) }).unwrap();
        let values = port(&mut h, t, "values", PortType::Channels);
        h.apply(Command::Connect { from: (index, "output".into()), to: (values, PORT_INNER_OUTPUT.into()) }).unwrap();
        let r = add(&mut h, KIND_REPLICATOR);
        set(&mut h, r, PARAM_TEMPLATE, ParamValue::Int(t.0 as i32));
        set(&mut h, r, PARAM_COPIES, ParamValue::Int(copies));
        let screen = add(&mut h, "output.screen");
        h.apply(Command::Connect { from: (r, "image".into()), to: (screen, "input".into()) }).unwrap();
        (h, t, r, index, screen)
    }

    /// Index nodes of the flattened view (copies), with their (index, count).
    fn indices(g: &Graph) -> Vec<(i32, i32)> {
        let mut v: Vec<(i32, i32)> = g
            .nodes()
            .filter(|n| n.kind == KIND_INDEX && is_synthetic(n.id))
            .map(|n| match (&n.params[PARAM_INDEX], &n.params[PARAM_COUNT]) {
                (ParamValue::Int(i), ParamValue::Int(c)) => (*i, *c),
                _ => panic!("int params"),
            })
            .collect();
        v.sort();
        v
    }

    #[test]
    fn a_graph_without_replicator_is_its_own_flattened_view() {
        let mut h = History::new(Graph::new());
        add(&mut h, "texture.color");
        let g = h.graph();
        assert!(std::ptr::eq(g.expanded(), g));
    }

    #[test]
    fn copies_are_indexed_and_their_outputs_merged() {
        let (h, t, r, _, screen) = example(3);
        let g = h.graph();
        let names: Vec<String> = g.outputs_of(r).into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["image", "image0", "image1", "image2", "values", "values0", "values1", "values2"]);
        assert_eq!(g.inputs_of(r), g.inputs_of(t));
        let e = g.expanded();
        assert!(!std::ptr::eq(e, g));
        assert_eq!(indices(e), [(0, 3), (1, 3), (2, 3)]);
        // The screen reads the merged layout, which reads the three copies of the color.
        let layout = e.effective_source(&PortRef { node: screen, port: "input".into() }).unwrap();
        assert_eq!(e.node(layout).unwrap().kind, "texture.layout");
        let inputs = e.effective_inputs(layout);
        assert_eq!(inputs.len(), 3);
        assert!(inputs.values().all(|c| is_synthetic(*c) && e.node(*c).unwrap().kind == "texture.color"));
        // Each copy of the color is bound to its own copy of the index node.
        let sources: BTreeSet<NodeId> = inputs.values().map(|c| e.node(*c).unwrap().bindings["color.r"].source).collect();
        assert_eq!(sources.len(), 3);
        let order = e.evaluation_order(&[screen]).unwrap();
        assert_eq!(order.iter().filter(|n| e.node(**n).unwrap().kind == KIND_INDEX).count(), 3);
        // The template itself is untouched and not evaluated for the screen.
        assert!(order.iter().all(|n| !g.is_descendant(*n, t)));
    }

    #[test]
    fn changing_the_number_of_copies_is_undone_and_keeps_the_copy_ids() {
        let (mut h, _, r, _, screen) = example(2);
        let before: BTreeSet<NodeId> = h.graph().expanded().nodes().map(|n| n.id).filter(|n| is_synthetic(*n)).collect();
        // A per-copy output linked, then fewer copies: the link stays and feeds nothing.
        let screen2 = add(&mut h, "output.screen");
        h.apply(Command::Connect { from: (r, "image1".into()), to: (screen2, "input".into()) }).unwrap();
        set(&mut h, r, PARAM_COPIES, ParamValue::Int(5));
        let e = h.graph().expanded();
        assert_eq!(indices(e), (0..5).map(|i| (i, 5)).collect::<Vec<_>>());
        let after: BTreeSet<NodeId> = e.nodes().map(|n| n.id).filter(|n| is_synthetic(*n)).collect();
        // Copies 0 and 1 keep their ids (their engine states survive).
        let copies_kept = before.iter().filter(|id| after.contains(id) && e.node(**id).unwrap().kind == "texture.color").count();
        assert_eq!(copies_kept, 2);
        assert_eq!(e.evaluation_order(&[screen]).unwrap().iter().filter(|n| e.node(**n).unwrap().kind == "texture.color").count(), 5);
        set(&mut h, r, PARAM_COPIES, ParamValue::Int(1));
        assert_eq!(indices(h.graph().expanded()), [(0, 1)]);
        assert!(h.graph().expanded().effective_source(&PortRef { node: screen2, port: "input".into() }).is_none());
        assert!(h.graph().links().any(|l| l.from.node == r && l.from.port == "image1"));
        h.undo().unwrap();
        assert_eq!(indices(h.graph().expanded()).len(), 5);
        h.undo().unwrap();
        assert_eq!(indices(h.graph().expanded()), [(0, 2), (1, 2)]);
        assert!(h.graph().expanded().effective_source(&PortRef { node: screen2, port: "input".into() }).is_some());
        h.redo().unwrap();
        assert_eq!(indices(h.graph().expanded()).len(), 5);
        // The ceiling is enforced.
        assert!(h.apply(Command::SetParam { node: r, param: PARAM_COPIES.into(), value: ParamValue::Int(MAX_COPIES as i32 + 1) }).is_err());
    }

    #[test]
    fn the_project_file_holds_no_copy_and_reloads_the_same() {
        let (mut h, _, r, _, _) = example(4);
        let screen2 = add(&mut h, "output.screen");
        h.apply(Command::Connect { from: (r, "image3".into()), to: (screen2, "input".into()) }).unwrap();
        let json = h.graph().to_json();
        let loaded = Graph::from_json(&json).unwrap();
        assert_eq!(&loaded, h.graph());
        assert_eq!(loaded.nodes().count(), h.graph().nodes().count());
        assert!(loaded.nodes().all(|n| !is_synthetic(n.id)));
        assert_eq!(indices(loaded.expanded()), indices(h.graph().expanded()));
        assert_eq!(loaded.expanded().nodes().count(), h.graph().expanded().nodes().count());
        // A file whose replicator lost its template still loads (its links then feed nothing).
        let mut g: serde_json::Value = serde_json::from_str(&json).unwrap();
        g["nodes"][r.0.to_string()]["params"][PARAM_TEMPLATE] = serde_json::json!({ "Int": 0 });
        let text = g.to_string();
        let loaded = Graph::from_json(&text).unwrap();
        assert!(loaded.replicator_template(r).is_none());
        assert!(loaded.links().any(|l| l.from.node == r && l.from.port == "image3"));
        assert!(loaded.expanded().effective_source(&PortRef { node: screen2, port: "input".into() }).is_none());
    }

    #[test]
    fn many_copies_nest_the_layouts_and_bindings_of_copies_are_refused() {
        let (mut h, _, r, _, screen) = example(40);
        let e = h.graph().expanded();
        let top = e.effective_source(&PortRef { node: screen, port: "input".into() }).unwrap();
        let groups = e.effective_inputs(top);
        assert_eq!(groups.len(), 3);
        assert!(groups.values().all(|g| e.node(*g).unwrap().kind == "texture.layout"));
        let c = add(&mut h, "channels.constant");
        let bound = h.apply(Command::BindParam { node: r, param: PARAM_COPIES.into(), binding: crate::Binding::new(c, "value") });
        assert!(bound.is_err());
    }

    #[test]
    fn nested_replicators_keep_their_own_index() {
        let (mut h, t, r, _, _) = example(2);
        // The outer template holds the replicator and its template: group them.
        let outer = h.apply(Command::Group { nodes: vec![t, r], name: Some("Outer".into()) }).unwrap().created.unwrap();
        let r2 = add(&mut h, KIND_REPLICATOR);
        set(&mut h, r2, PARAM_TEMPLATE, ParamValue::Int(outer.0 as i32));
        set(&mut h, r2, PARAM_COPIES, ParamValue::Int(3));
        // 3 outer copies of 2 inner copies: the inner copies keep the inner index, while the
        // copy of the inner template held by each outer copy gets the outer index.
        let v = indices(h.graph().expanded());
        let count = |x: (i32, i32)| v.iter().filter(|y| **y == x).count();
        assert_eq!((count((0, 2)), count((1, 2))), (1 + 3, 1 + 3));
        assert_eq!((count((0, 3)), count((1, 3)), count((2, 3))), (1, 1, 1));
        assert_eq!(v.len(), 2 + 3 * 2 + 3);
    }
}
