//! Subgraphs: components, component ports, exposed parameters, paths, files.
//!
//! The graph stays flat: each node carries the component that contains it (`Node::parent`,
//! absent at the root) and identifiers are unique across the whole project. A component
//! (`component`) is a structural node; its ports are the `component.input` and
//! `component.output` nodes it contains (the node name is the port name, its `type`
//! parameter is the type). A link always connects two nodes of the same level.
//!
//! Evaluation flattens without copying anything: [`Graph::effective_source`] follows a link
//! through the ports down to the computed node that produces the data. Each instance of a
//! component has its own nodes, hence its own caches and states (feedback, video).
//!
//! Addressing (planned for the MCP): [`Graph::path`] and [`Graph::resolve_path`]
//! (`Component/Subcomponent/Node`, a segment can also be written `#id` or `name#id`).

use std::collections::{BTreeMap, BTreeSet};

use projekt_i18n::t;
use serde::{Deserialize, Serialize};

use crate::{Command, Graph, GraphError, Link, MAX_NUMBERED_INPUTS, Node, NodeId, NodeKindDef, ParamDef, ParamValue, PortDef, PortRef, PortType, registry};

/// Kind of a component.
pub const KIND_COMPONENT: &str = "component";
/// Kind of a component input.
pub const KIND_INPUT: &str = "component.input";
/// Kind of a component output.
pub const KIND_OUTPUT: &str = "component.output";
/// Type parameter of a component port.
pub const PARAM_TYPE: &str = "type";
/// (Only) output port of a `component.input` node.
pub const PORT_INNER_INPUT: &str = "output";
/// (Only) input port of a `component.output` node.
pub const PORT_INNER_OUTPUT: &str = "input";
/// Format marker of `*.projekt-comp` files.
pub const FILE_FORMAT: &str = "projekt.component";
/// Extension of component files.
pub const EXTENSION: &str = "projekt-comp";

const TYPES: [PortType; 4] = [PortType::Texture, PortType::Channels, PortType::Geometry, PortType::Value];

/// `type` parameter of component ports (drop-down list).
pub fn type_param() -> ParamDef {
    ParamDef::new(PARAM_TYPE, ParamValue::Int(0)).choices(4)
}

/// Value of the `type` parameter for a port type.
pub fn int_of_type(t: PortType) -> i32 {
    TYPES.iter().position(|x| *x == t).unwrap_or(0) as i32
}

fn type_from_int(v: i32) -> PortType {
    TYPES.get(v.max(0) as usize).copied().unwrap_or(PortType::Texture)
}

/// Internal parameter exposed on a component: the node (a descendant of the component) and
/// its parameter. The value stays in the node; the component only holds a shortcut to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExposedParam {
    pub node: NodeId,
    pub param: String,
}

/// Content of a `*.projekt-comp` file: a component (the first node, without a parent),
/// all its content and its internal links.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentFile {
    pub format: String,
    pub version: u32,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
}

impl ComponentFile {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("component serializes")
    }

    pub fn from_json(text: &str) -> Result<Self, GraphError> {
        crate::graph::reject_legacy(text)?;
        let f: Self = serde_json::from_str(text).map_err(|e| GraphError::Json(e.to_string()))?;
        if f.format != FILE_FORMAT {
            return Err(GraphError::Json(t!("error.graph.component.unexpected_format", found = f.format, expected = FILE_FORMAT)));
        }
        if f.version == 0 || f.version > crate::MODEL_VERSION {
            return Err(GraphError::UnsupportedVersion(f.version));
        }
        match f.nodes.first() {
            Some(n) if n.kind == KIND_COMPONENT && n.parent.is_none() => Ok(f),
            _ => Err(GraphError::Json(t!("error.graph.component.not_a_component_file"))),
        }
    }

    /// Name of the contained component.
    pub fn name(&self) -> &str {
        self.nodes.first().map_or("", |n| n.name.as_str())
    }

    /// Batch that imports the component into `g` (new identifiers), at `position`, in the
    /// component `parent` (root if `None`). Also returns the identifier of the created component.
    pub fn import_command(&self, g: &Graph, position: [f32; 2], parent: Option<NodeId>) -> Result<(Command, NodeId), GraphError> {
        let root = self.nodes.first().ok_or(GraphError::Json(t!("error.graph.component.empty")))?;
        let first_id = g.next_node_id().0;
        let new_ids: BTreeMap<NodeId, NodeId> =
            self.nodes.iter().enumerate().map(|(i, n)| (n.id, NodeId(first_id + i as u64))).collect();
        let mut nodes = self.nodes.clone();
        // Parents first: a node can only be restored in an existing component.
        let depth = |n: &Node| {
            let mut p = 0;
            let mut current = n.parent;
            while let Some(c) = current {
                p += 1;
                current = self.nodes.iter().find(|x| x.id == c).and_then(|x| x.parent);
                if p > self.nodes.len() {
                    break;
                }
            }
            p
        };
        nodes.sort_by_key(|n| depth(n));
        let mut cmds = vec![];
        let mut bindings = vec![];
        for n in nodes {
            let mut copy = n.clone();
            copy.id = new_ids[&n.id];
            if n.id == root.id {
                copy.parent = parent;
                copy.position = position;
            } else {
                copy.parent = Some(*n.parent.and_then(|p| new_ids.get(&p)).ok_or(GraphError::UnknownNode(n.id))?);
            }
            remap_references(&mut copy, &new_ids);
            for (param, mut l) in std::mem::take(&mut copy.bindings) {
                let Some(source) = new_ids.get(&l.source) else { continue };
                l.source = *source;
                bindings.push(Command::BindParam { node: copy.id, param, binding: l });
            }
            for (param, mut e) in std::mem::take(&mut copy.expressions) {
                e.remap(|id, _| id.and_then(|id| new_ids.get(&id).copied()));
                bindings.push(Command::SetExpression { node: copy.id, param, expression: e });
            }
            for e in copy.exposed.values_mut() {
                if let Some(nv) = new_ids.get(&e.node) {
                    e.node = *nv;
                }
            }
            cmds.push(Command::RestoreNode { node: copy, links: vec![] });
        }
        for l in &self.links {
            let (Some(from_id), Some(to_id)) = (new_ids.get(&l.from.node), new_ids.get(&l.to.node)) else { continue };
            cmds.push(Command::Connect { from: (*from_id, l.from.port.clone()), to: (*to_id, l.to.port.clone()) });
        }
        cmds.extend(bindings);
        Ok((Command::Batch(cmds), new_ids[&root.id]))
    }
}

/// A parameter that designates a node (the target of a feedback) follows the copy when its
/// target is copied along with it.
pub fn remap_references(n: &mut Node, new_ids: &BTreeMap<NodeId, NodeId>) {
    if n.kind == "texture.feedback"
        && let Some(ParamValue::Int(v)) = n.params.get_mut("target")
        && *v > 0
        && let Some(nv) = new_ids.get(&NodeId(*v as u64))
    {
        *v = nv.0 as i32;
    }
    // A replicator copied with its template uses the copy of the template.
    if n.kind == crate::replicator::KIND_REPLICATOR
        && let Some(ParamValue::Int(v)) = n.params.get_mut(crate::replicator::PARAM_TEMPLATE)
        && *v > 0
        && let Some(nv) = new_ids.get(&NodeId(*v as u64))
    {
        *v = nv.0 as i32;
    }
}

impl Graph {
    /// True if `id` is a component.
    pub fn is_component(&self, id: NodeId) -> bool {
        self.node(id).is_some_and(|n| n.kind == KIND_COMPONENT)
    }

    /// True if `id` is a component input or output.
    pub fn is_port(&self, id: NodeId) -> bool {
        self.node(id).is_some_and(|n| is_port_kind(&n.kind))
    }

    /// Component that contains `id` (`None` at the root or if the node does not exist).
    pub fn parent_of(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).and_then(|n| n.parent)
    }

    /// Nodes directly contained in `parent` (`None`: the root).
    pub fn children(&self, parent: Option<NodeId>) -> impl Iterator<Item = &Node> {
        self.nodes().filter(move |n| n.parent == parent)
    }

    /// True if `n` is contained (directly or not) in `ancestor`.
    pub fn is_descendant(&self, n: NodeId, ancestor: NodeId) -> bool {
        let mut current = self.parent_of(n);
        let mut guard = 0;
        while let Some(c) = current {
            if c == ancestor {
                return true;
            }
            guard += 1;
            if guard > self.nodes.len() {
                return false;
            }
            current = self.parent_of(c);
        }
        false
    }

    /// Components of the path from the root down to `level` included (breadcrumb).
    pub fn ancestors(&self, level: Option<NodeId>) -> Vec<NodeId> {
        let mut v = vec![];
        let mut current = level;
        while let Some(c) = current {
            if v.contains(&c) || self.node(c).is_none() {
                break;
            }
            v.push(c);
            current = self.parent_of(c);
        }
        v.reverse();
        v
    }

    /// Type of a component port (`type` parameter).
    pub fn port_type(&self, id: NodeId) -> PortType {
        match self.node(id).and_then(|n| n.params.get(PARAM_TYPE)) {
            Some(ParamValue::Int(v)) => type_from_int(*v),
            _ => PortType::Texture,
        }
    }

    /// Port node (`component.input` if `input`, otherwise `component.output`) named `name` in `c`.
    pub fn component_port(&self, c: NodeId, name: &str, input: bool) -> Option<NodeId> {
        let kind = if input { KIND_INPUT } else { KIND_OUTPUT };
        self.children(Some(c)).find(|n| n.kind == kind && n.name == name).map(|n| n.id)
    }

    /// Inputs of the node `id` as it presents them (those of a component depend on its
    /// content, the one of a component output on its type).
    pub fn inputs_of(&self, id: NodeId) -> Vec<PortDef> {
        let Some(n) = self.node(id) else { return vec![] };
        match n.kind.as_str() {
            KIND_COMPONENT => self
                .children(Some(id))
                .filter(|e| e.kind == KIND_INPUT)
                .map(|e| PortDef { name: e.name.clone(), type_: self.port_type(e.id), optional: true })
                .collect(),
            KIND_OUTPUT => vec![PortDef { name: PORT_INNER_OUTPUT.into(), type_: self.port_type(id), optional: true }],
            KIND_INPUT => vec![],
            crate::replicator::KIND_REPLICATOR => self.replicator_inputs(id),
            k => {
                let Some(def) = registry().get(k) else { return vec![] };
                let mut ports = def.inputs.clone();
                self.grow_inputs(id, def, &mut ports);
                ports
            }
        }
    }

    /// Appends, after the declared inputs of the growing family of `def`, those up to one past
    /// the last linked one, once all the declared ones are in use up to the last.
    fn grow_inputs(&self, id: NodeId, def: &NodeKindDef, ports: &mut Vec<PortDef>) {
        let Some(last) = ports.iter().rposition(|p| def.growing_index(&p.name).is_some()) else { return };
        let Some(declared) = def.growing_index(&ports[last].name) else { return };
        let linked = self.links().filter(|l| l.to.node == id).filter_map(|l| def.growing_index(&l.to.port)).max().unwrap_or(0);
        if linked < declared {
            return;
        }
        let type_ = ports[last].type_;
        let added = (declared + 1..=(linked + 1).min(MAX_NUMBERED_INPUTS))
            .map(|i| PortDef { name: format!("{}{i}", def.growing_input), type_, optional: true });
        ports.splice(last + 1..last + 1, added);
    }

    /// Outputs of the node `id` as it presents them (see [`Graph::inputs_of`]).
    pub fn outputs_of(&self, id: NodeId) -> Vec<PortDef> {
        let Some(n) = self.node(id) else { return vec![] };
        match n.kind.as_str() {
            KIND_COMPONENT => self
                .children(Some(id))
                .filter(|e| e.kind == KIND_OUTPUT)
                .map(|e| PortDef { name: e.name.clone(), type_: self.port_type(e.id), optional: false })
                .collect(),
            KIND_INPUT => vec![PortDef { name: PORT_INNER_INPUT.into(), type_: self.port_type(id), optional: false }],
            KIND_OUTPUT => vec![],
            crate::replicator::KIND_REPLICATOR => self.replicator_outputs(id),
            k => registry().get(k).map(|d| d.outputs.clone()).unwrap_or_default(),
        }
    }

    /// Computed node that feeds the input `to`, following the link then the component ports
    /// crossed (`None` if the chain leads nowhere: unlinked input or port).
    pub fn effective_source(&self, to: &PortRef) -> Option<NodeId> {
        self.effective_output(to).map(|p| p.node)
    }

    /// Like [`Graph::effective_source`], with the output port of the computed node (a node can
    /// have several outputs, e.g. `texture.video` and its "motion" output).
    pub fn effective_output(&self, to: &PortRef) -> Option<PortRef> {
        let mut from = self.links().find(|l| l.to == *to)?.from.clone();
        for _ in 0..=self.nodes.len() {
            let n = self.node(from.node)?;
            match n.kind.as_str() {
                KIND_COMPONENT => {
                    let s = self.component_port(from.node, &from.port, false)?;
                    from = self.links().find(|l| l.to.node == s && l.to.port == PORT_INNER_OUTPUT)?.from.clone();
                }
                KIND_INPUT => {
                    let c = n.parent?;
                    from = self.links().find(|l| l.to.node == c && l.to.port == n.name)?.from.clone();
                }
                // Its copies only exist in the flattened view (see `Graph::expanded`).
                crate::replicator::KIND_REPLICATOR => return None,
                _ => return Some(from),
            }
        }
        None
    }

    /// Like [`Graph::effective_inputs`], with the output port that feeds each input.
    pub fn effective_input_ports(&self, id: NodeId) -> BTreeMap<String, PortRef> {
        self.links()
            .filter(|l| l.to.node == id)
            .filter_map(|l| self.effective_output(&l.to).map(|s| (l.to.port.clone(), s)))
            .collect()
    }

    /// Linked inputs of the node `id` and the computed node that feeds each one, component
    /// ports crossed (this is the flattened graph the engine sees).
    pub fn effective_inputs(&self, id: NodeId) -> BTreeMap<String, NodeId> {
        self.links()
            .filter(|l| l.to.node == id)
            .filter_map(|l| self.effective_source(&l.to).map(|s| (l.to.port.clone(), s)))
            .collect()
    }

    /// Node where a link to `p` really arrives (the component input if `p` is a port of a
    /// component), to follow the flattened graph.
    pub(crate) fn arrival(&self, p: &PortRef) -> NodeId {
        if self.is_component(p.node) {
            self.component_port(p.node, &p.port, true).unwrap_or(p.node)
        } else {
            p.node
        }
    }

    /// Node from which a link from `p` really starts (the component output if `p` is a port
    /// of a component).
    pub(crate) fn departure(&self, p: &PortRef) -> NodeId {
        if self.is_component(p.node) {
            self.component_port(p.node, &p.port, false).unwrap_or(p.node)
        } else {
            p.node
        }
    }

    /// Path segment of a node: its name if unique at its level, otherwise `name#id`.
    fn segment(&self, n: &Node) -> String {
        let same_name = self.children(n.parent).filter(|x| x.name == n.name).count();
        if same_name == 1 && !n.name.contains('/') && !n.name.contains('#') {
            n.name.clone()
        } else {
            format!("{}#{}", n.name.replace('/', "_"), n.id.0)
        }
    }

    /// Path of a node from the root (`Component/Node`), resolved by [`Graph::resolve_path`].
    pub fn path(&self, id: NodeId) -> Option<String> {
        let n = self.node(id)?;
        let mut segments: Vec<String> =
            self.ancestors(n.parent).iter().filter_map(|c| self.node(*c)).map(|c| self.segment(c)).collect();
        segments.push(self.segment(n));
        Some(segments.join("/"))
    }

    /// Node designated by a path `A/B/C` from the root. A segment is a name (unique at its
    /// level), `#id` or `name#id`.
    pub fn resolve_path(&self, path: &str) -> Result<NodeId, GraphError> {
        let mut level: Option<NodeId> = None;
        let mut found = None;
        for seg in path.split('/').map(str::trim).filter(|s| !s.is_empty()) {
            let id = match seg.rsplit_once('#').and_then(|(_, id)| id.parse::<u64>().ok()) {
                Some(id) => self
                    .node(NodeId(id))
                    .filter(|n| n.parent == level)
                    .map(|n| n.id)
                    .ok_or_else(|| GraphError::PathNotFound(path.to_string()))?,
                None => {
                    let mut candidates = self.children(level).filter(|n| n.name == seg);
                    let first = candidates.next().ok_or_else(|| GraphError::PathNotFound(path.to_string()))?;
                    if candidates.next().is_some() {
                        return Err(GraphError::AmbiguousPath(seg.to_string()));
                    }
                    first.id
                }
            };
            found = Some(id);
            level = Some(id);
        }
        found.ok_or_else(|| GraphError::PathNotFound(path.to_string()))
    }

    /// Valid exposed parameters of a component: (displayed name, node, parameter definition).
    /// Those whose node has disappeared or left the component are ignored.
    pub fn exposed_params(&self, c: NodeId) -> Vec<(String, NodeId, ParamDef)> {
        let Some(n) = self.node(c) else { return vec![] };
        n.exposed
            .iter()
            .filter(|(_, e)| self.is_descendant(e.node, c))
            .filter_map(|(name, e)| {
                let k = registry().get(&self.node(e.node)?.kind)?;
                Some((name.clone(), e.node, k.param(&e.param)?.clone()))
            })
            .collect()
    }

    /// Free port name in `c` for a port of kind `kind`, starting from `base`.
    pub fn free_port_name(&self, c: Option<NodeId>, kind: &str, base: &str) -> String {
        let taken = |name: &str| c.is_some_and(|c| self.children(Some(c)).any(|e| e.kind == kind && e.name == name));
        let base = if base.trim().is_empty() { "port" } else { base };
        if !taken(base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base}{i}")).find(|n| !taken(n)).expect("free name")
    }

    /// Command that adds a node of kind `kind` in the component `parent` (root if `None`),
    /// with default values; a port gets a free name.
    pub fn add_command(&self, kind: &str, position: [f32; 2], parent: Option<NodeId>) -> Result<Command, GraphError> {
        let def = registry().get(kind).ok_or_else(|| GraphError::UnknownNodeKind(kind.to_string()))?;
        if parent.is_none() && !is_port_kind(kind) {
            return Ok(Command::AddNode { kind: kind.into(), position, name: None });
        }
        let name = match kind {
            KIND_INPUT => self.free_port_name(parent, kind, "entree"),
            KIND_OUTPUT => self.free_port_name(parent, kind, "sortie"),
            _ => def.label.clone(),
        };
        let node = Node {
            id: self.next_node_id(),
            kind: kind.into(),
            name,
            position,
            params: def.params.iter().map(|p| (p.id.clone(), p.default.clone())).collect(),
            bindings: BTreeMap::new(),
            expressions: BTreeMap::new(),
            parent,
            exposed: BTreeMap::new(),
            size: None,
        };
        Ok(Command::RestoreNode { node, links: vec![] })
    }

    /// Content of a component ready to be saved in a `*.projekt-comp` file: the component
    /// (without parent or position), all its content and the internal links.
    pub fn export_component(&self, c: NodeId) -> Result<ComponentFile, GraphError> {
        let root = self.node(c).ok_or(GraphError::UnknownNode(c))?;
        if root.kind != KIND_COMPONENT {
            return Err(GraphError::NotAComponent(c));
        }
        let mut r = root.clone();
        r.parent = None;
        r.position = [0.0, 0.0];
        let mut nodes = vec![r];
        nodes.extend(self.nodes().filter(|n| self.is_descendant(n.id, c)).cloned());
        let ids: BTreeSet<NodeId> = nodes.iter().map(|n| n.id).collect();
        // Bindings to the outside: impossible (same level), but only the inside is kept.
        for n in &mut nodes {
            n.bindings.retain(|_, l| ids.contains(&l.source));
            // An expression is kept without the node it cites: it says so once imported.
            for e in n.expressions.values_mut() {
                e.remap(|id, _| id.filter(|id| ids.contains(id)));
            }
        }
        let links = self.links().filter(|l| ids.contains(&l.from.node) && ids.contains(&l.to.node) && l.to.node != c && l.from.node != c).cloned().collect();
        Ok(ComponentFile { format: FILE_FORMAT.into(), version: crate::MODEL_VERSION, nodes, links })
    }

    // ------------------------------------------------------------------ validations

    /// Checks the placement of a node (not yet, or no longer, in the graph): existing parent
    /// that is a component, port always inside a component, unique port name.
    pub(crate) fn check_placement(&self, n: &Node) -> Result<(), GraphError> {
        if let Some(p) = n.parent {
            if p == n.id {
                return Err(GraphError::InvalidParent(n.id));
            }
            match self.node(p) {
                Some(c) if c.kind == KIND_COMPONENT => {}
                Some(_) => return Err(GraphError::NotAComponent(p)),
                None => return Err(GraphError::UnknownNode(p)),
            }
        }
        if is_port_kind(&n.kind) {
            let c = n.parent.ok_or(GraphError::PortOutsideComponent)?;
            if self.children(Some(c)).any(|e| e.id != n.id && e.kind == n.kind && e.name == n.name) {
                return Err(GraphError::PortExists(n.name.clone()));
            }
        }
        if n.kind != KIND_COMPONENT && !n.exposed.is_empty() {
            return Err(GraphError::NotAComponent(n.id));
        }
        if n.exposed.keys().any(|k| k.trim().is_empty()) {
            return Err(GraphError::EmptyName);
        }
        Ok(())
    }

    /// The parents of all the nodes form a tree (no loop).
    pub(crate) fn check_tree(&self) -> Result<(), GraphError> {
        for n in self.nodes() {
            let mut current = n.parent;
            let mut steps = 0;
            while let Some(c) = current {
                steps += 1;
                if c == n.id || steps > self.nodes.len() {
                    return Err(GraphError::InvalidParent(n.id));
                }
                current = self.parent_of(c);
            }
        }
        Ok(())
    }

    /// Links that touch a component port `port`: internal links of the port node and
    /// external links of the matching port of the component.
    pub(crate) fn port_links(&self, port: NodeId) -> Vec<Link> {
        let Some(n) = self.node(port) else { return vec![] };
        let Some(c) = n.parent else { return vec![] };
        self.links()
            .filter(|l| {
                l.from.node == port
                    || l.to.node == port
                    || (n.kind == KIND_INPUT && l.to.node == c && l.to.port == n.name)
                    || (n.kind == KIND_OUTPUT && l.from.node == c && l.from.port == n.name)
            })
            .cloned()
            .collect()
    }

    // ------------------------------------------------------------------ plans

    /// Primitive commands that group `nodes` into a component named `name`. Links that
    /// cross the selection become ports.
    pub(crate) fn group_plan(&self, nodes: &[NodeId], name: Option<String>) -> Result<(Vec<Command>, NodeId), GraphError> {
        let selection: BTreeSet<NodeId> = nodes.iter().copied().collect();
        if selection.is_empty() {
            return Err(GraphError::EmptySelection);
        }
        let mut parent = None;
        for (i, id) in selection.iter().enumerate() {
            let n = self.node(*id).ok_or(GraphError::UnknownNode(*id))?;
            if is_port_kind(&n.kind) {
                return Err(GraphError::PortNotGroupable);
            }
            if i == 0 {
                parent = n.parent;
            } else if n.parent != parent {
                return Err(GraphError::DifferentLevels);
            }
        }
        // Parameter bindings and expressions do not cross a component.
        for n in self.nodes() {
            if self.reads_across(n, &selection) {
                return Err(GraphError::BindingCrossesBoundary);
            }
        }
        let name = name.unwrap_or_else(|| t!("graph.component.default_name"));
        if name.trim().is_empty() {
            return Err(GraphError::EmptyName);
        }
        let positions: Vec<[f32; 2]> = selection.iter().filter_map(|n| self.node(*n)).map(|n| n.position).collect();
        let (mut min, mut max) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in &positions {
            for k in 0..2 {
                min[k] = min[k].min(p[k]);
                max[k] = max[k].max(p[k]);
            }
        }
        let center = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];

        let incoming: Vec<&Link> =
            self.links().filter(|l| selection.contains(&l.to.node) && !selection.contains(&l.from.node)).collect();
        let outgoing: Vec<&Link> =
            self.links().filter(|l| selection.contains(&l.from.node) && !selection.contains(&l.to.node)).collect();
        // One port per distinct source (inputs) and per distinct internal output (outputs).
        let mut input_ports: BTreeMap<PortRef, Vec<&Link>> = BTreeMap::new();
        for l in &incoming {
            input_ports.entry(l.from.clone()).or_default().push(l);
        }
        let mut output_ports: BTreeMap<PortRef, Vec<&Link>> = BTreeMap::new();
        for l in &outgoing {
            output_ports.entry(l.from.clone()).or_default().push(l);
        }

        let mut next_id = self.next_node_id().0;
        let mut new_id = || {
            let id = NodeId(next_id);
            next_id += 1;
            id
        };
        let c = new_id();
        let mut cmds: Vec<Command> = incoming.iter().chain(&outgoing).map(|l| disconnect_command(l)).collect();
        cmds.push(Command::RestoreNode { node: structural_node(c, KIND_COMPONENT, &name, center, parent, None), links: vec![] });
        cmds.push(Command::Reparent { nodes: selection.iter().copied().collect(), parent: Some(c) });

        let mut taken_names: Vec<String> = vec![];
        let mut free_name = |base: &str| {
            let base = if base.is_empty() { "port" } else { base };
            let name = std::iter::once(base.to_string())
                .chain((2..).map(|i| format!("{base}{i}")))
                .find(|n| !taken_names.contains(n))
                .expect("free name");
            taken_names.push(name.clone());
            name
        };
        let mut connections = vec![];
        for (source, links) in &input_ports {
            let type_ = self.outputs_of(source.node).into_iter().find(|p| p.name == source.port).map_or(PortType::Texture, |p| p.type_);
            let port_name = free_name(&links[0].to.port);
            let y = links.iter().filter_map(|l| self.node(l.to.node)).map(|n| n.position[1]).fold(f32::MAX, f32::min);
            let e = new_id();
            cmds.push(Command::RestoreNode {
                node: structural_node(e, KIND_INPUT, &port_name, [min[0] - 260.0, y], Some(c), Some(type_)),
                links: vec![],
            });
            for l in links {
                connections.push(Command::Connect { from: (e, PORT_INNER_INPUT.into()), to: (l.to.node, l.to.port.clone()) });
            }
            connections.push(Command::Connect { from: (source.node, source.port.clone()), to: (c, port_name) });
        }
        let mut taken_output_names: Vec<String> = vec![];
        for (source, links) in &output_ports {
            let type_ = self.outputs_of(source.node).into_iter().find(|p| p.name == source.port).map_or(PortType::Texture, |p| p.type_);
            let base = source.port.clone();
            let port_name = std::iter::once(base.clone())
                .chain((2..).map(|i| format!("{base}{i}")))
                .find(|n| !taken_output_names.contains(n))
                .expect("free name");
            taken_output_names.push(port_name.clone());
            let y = self.node(source.node).map_or(center[1], |n| n.position[1]);
            let s = new_id();
            cmds.push(Command::RestoreNode {
                node: structural_node(s, KIND_OUTPUT, &port_name, [max[0] + 260.0, y], Some(c), Some(type_)),
                links: vec![],
            });
            connections.push(Command::Connect { from: (source.node, source.port.clone()), to: (s, PORT_INNER_OUTPUT.into()) });
            for l in links {
                connections.push(Command::Connect { from: (c, port_name.clone()), to: (l.to.node, l.to.port.clone()) });
            }
        }
        cmds.extend(connections);
        Ok((cmds, c))
    }

    /// Primitive commands that ungroup the component `c`: its content goes back to the level
    /// of the component, the links that went through its ports are restored directly.
    pub(crate) fn ungroup_plan(&self, c: NodeId) -> Result<Vec<Command>, GraphError> {
        let comp = self.node(c).ok_or(GraphError::UnknownNode(c))?;
        if comp.kind != KIND_COMPONENT {
            return Err(GraphError::NotAComponent(c));
        }
        let parent = comp.parent;
        let children: Vec<&Node> = self.children(Some(c)).collect();
        let ports: Vec<NodeId> = children.iter().filter(|n| is_port_kind(&n.kind)).map(|n| n.id).collect();
        let content: Vec<NodeId> = children.iter().filter(|n| !is_port_kind(&n.kind)).map(|n| n.id).collect();

        let mut to_remove: BTreeSet<Link> = self.links().filter(|l| l.from.node == c || l.to.node == c).cloned().collect();
        let mut reconnections = vec![];
        for p in &ports {
            let n = self.node(*p).expect("port");
            to_remove.extend(self.links().filter(|l| l.from.node == *p || l.to.node == *p).cloned());
            if n.kind == KIND_INPUT {
                let source = self.links().find(|l| l.to.node == c && l.to.port == n.name).map(|l| l.from.clone());
                if let Some(source) = source {
                    for l in self.links().filter(|l| l.from.node == *p) {
                        reconnections.push(Command::Connect { from: (source.node, source.port.clone()), to: (l.to.node, l.to.port.clone()) });
                    }
                }
            } else {
                let source = self.links().find(|l| l.to.node == *p).map(|l| l.from.clone());
                if let Some(source) = source {
                    for l in self.links().filter(|l| l.from.node == c && l.from.port == n.name) {
                        reconnections.push(Command::Connect { from: (source.node, source.port.clone()), to: (l.to.node, l.to.port.clone()) });
                    }
                }
            }
        }
        let mut cmds: Vec<Command> = to_remove.iter().map(disconnect_command).collect::<Vec<_>>();
        cmds.extend(ports.iter().map(|p| Command::RemoveNode { node: *p }));
        if !content.is_empty() {
            cmds.push(Command::Reparent { nodes: content, parent });
        }
        cmds.extend(reconnections);
        cmds.push(Command::RemoveNode { node: c });
        Ok(cmds)
    }

    /// True if a binding or an expression of `n` reads a node on the other side of the border of
    /// `selection` (a cited node that is gone is on no side).
    fn reads_across(&self, n: &Node, selection: &BTreeSet<NodeId>) -> bool {
        let inside = selection.contains(&n.id);
        let cited = n.expressions.values().flat_map(|e| e.source_ids()).filter(|s| self.nodes.contains_key(s));
        n.bindings.values().map(|l| l.source).chain(cited).any(|s| selection.contains(&s) != inside)
    }

    /// Moves `nodes` (of the same level) into `parent`, validating nothing but the
    /// structure; returns the previous parent.
    pub(crate) fn reparent(&mut self, nodes: &[NodeId], parent: Option<NodeId>) -> Result<Option<NodeId>, GraphError> {
        let selection: BTreeSet<NodeId> = nodes.iter().copied().collect();
        if selection.is_empty() {
            return Err(GraphError::EmptySelection);
        }
        let mut previous = None;
        for (i, id) in selection.iter().enumerate() {
            let n = self.node(*id).ok_or(GraphError::UnknownNode(*id))?;
            if is_port_kind(&n.kind) {
                return Err(GraphError::PortNotGroupable);
            }
            if i == 0 {
                previous = n.parent;
            } else if n.parent != previous {
                return Err(GraphError::DifferentLevels);
            }
        }
        if let Some(p) = parent {
            if !self.is_component(p) {
                return Err(if self.node(p).is_some() { GraphError::NotAComponent(p) } else { GraphError::UnknownNode(p) });
            }
            if selection.contains(&p) || selection.iter().any(|s| self.is_descendant(p, *s)) {
                return Err(GraphError::InvalidParent(p));
            }
        }
        if parent == previous {
            return Ok(previous);
        }
        for l in self.links() {
            if selection.contains(&l.from.node) != selection.contains(&l.to.node) {
                return Err(GraphError::LinkCrossesBoundary);
            }
        }
        for n in self.nodes() {
            if self.reads_across(n, &selection) {
                return Err(GraphError::BindingCrossesBoundary);
            }
        }
        for id in &selection {
            self.nodes.get_mut(id).expect("node exists").parent = parent;
        }
        Ok(previous)
    }
}

/// True for the kinds `component.input` and `component.output`.
pub fn is_port_kind(kind: &str) -> bool {
    kind == KIND_INPUT || kind == KIND_OUTPUT
}

fn disconnect_command(l: &Link) -> Command {
    Command::Disconnect { from: (l.from.node, l.from.port.clone()), to: (l.to.node, l.to.port.clone()) }
}

fn structural_node(id: NodeId, kind: &str, name: &str, position: [f32; 2], parent: Option<NodeId>, type_: Option<PortType>) -> Node {
    let params = match type_ {
        Some(t) => [(PARAM_TYPE.to_string(), ParamValue::Int(int_of_type(t)))].into_iter().collect(),
        None => BTreeMap::new(),
    };
    Node { id, kind: kind.into(), name: name.into(), position, params, bindings: BTreeMap::new(), expressions: BTreeMap::new(), parent, exposed: BTreeMap::new(), size: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::History;

    fn add_node(h: &mut History, kind: &str, x: f32) -> NodeId {
        h.apply(Command::AddNode { kind: kind.into(), position: [x, 0.0], name: None }).unwrap().created.unwrap()
    }
    fn link_nodes(h: &mut History, from: NodeId, to: NodeId, port: &str) {
        h.apply(Command::Connect { from: (from, "output".into()), to: (to, port.into()) }).unwrap();
    }
    fn content(g: &Graph) -> (Vec<Node>, Vec<Link>) {
        (g.nodes().cloned().collect(), g.links().cloned().collect())
    }

    /// color -> blur -> mix.a ; noise -> mix.b ; mix -> output ; lfo bound to the blur.
    fn example_graph() -> (History, [NodeId; 5]) {
        let mut h = History::new(Graph::new());
        let c = add_node(&mut h, "texture.color", 0.0);
        let f = add_node(&mut h, "texture.blur", 200.0);
        let b = add_node(&mut h, "texture.noise", 0.0);
        let m = add_node(&mut h, "texture.mix", 400.0);
        let s = add_node(&mut h, "output.screen", 600.0);
        link_nodes(&mut h, c, f, "input");
        link_nodes(&mut h, f, m, "a");
        link_nodes(&mut h, b, m, "b");
        link_nodes(&mut h, m, s, "input");
        (h, [c, f, b, m, s])
    }

    #[test]
    fn group_then_ungroup_gives_back_the_same_graph() {
        let (mut h, [c, f, b, m, s]) = example_graph();
        let before = content(h.graph());
        let order_before = h.graph().evaluation_order(&[s]).unwrap();
        let comp = h.apply(Command::Group { nodes: vec![f, m], name: Some("Effet".into()) }).unwrap().created.unwrap();
        let g = h.graph();
        assert!(g.is_component(comp));
        assert_eq!(g.parent_of(f), Some(comp));
        assert_eq!(g.parent_of(m), Some(comp));
        // Two inputs (color and noise), one output (mix).
        let inputs: Vec<_> = g.inputs_of(comp).into_iter().map(|p| p.name).collect();
        let outputs: Vec<_> = g.outputs_of(comp).into_iter().map(|p| (p.name, p.type_)).collect();
        assert_eq!(inputs.len(), 2, "{inputs:?}");
        assert_eq!(outputs, vec![("output".to_string(), PortType::Texture)]);
        // The flattened graph is the same: same effective sources, same evaluation order.
        assert_eq!(g.effective_inputs(f)["input"], c);
        assert_eq!(g.effective_inputs(m)["b"], b);
        assert_eq!(g.effective_inputs(s)["input"], m);
        assert_eq!(g.evaluation_order(&[s]).unwrap(), order_before);
        // All the nodes (structural ones included) requested: the structural ones are ignored.
        let all: Vec<NodeId> = g.nodes().map(|n| n.id).collect();
        assert!(g.evaluation_order(&all).unwrap().iter().all(|n| !g.is_component(*n) && !g.is_port(*n)));

        h.apply(Command::Ungroup { component: comp }).unwrap();
        assert_eq!(content(h.graph()), before);
        // Undoing the ungroup gives back the component, undoing the group gives the initial state.
        h.undo().unwrap();
        assert!(h.graph().is_component(comp));
        assert_eq!(h.graph().effective_inputs(s)["input"], m);
        h.undo().unwrap();
        assert_eq!(content(h.graph()), before);
        // Redoing replays identically (same identifiers).
        h.redo().unwrap();
        assert!(h.graph().is_component(comp));
        assert_eq!(h.graph().parent_of(f), Some(comp));
    }

    #[test]
    fn grouping_is_refused_when_a_binding_crosses_and_nothing_changes() {
        let (mut h, [_, f, _, m, _]) = example_graph();
        let lfo = add_node(&mut h, "channels.constant", 0.0);
        h.apply(Command::BindParam { node: f, param: "radius".into(), binding: crate::Binding::new(lfo, "value") }).unwrap();
        let before = content(h.graph());
        let rev = h.graph().revision();
        assert_eq!(h.apply(Command::Group { nodes: vec![f, m], name: None }).unwrap_err(), GraphError::BindingCrossesBoundary);
        assert_eq!(content(h.graph()), before);
        assert_eq!(h.graph().revision(), rev);
        // With its source, the binding stays inside: accepted.
        h.apply(Command::Group { nodes: vec![f, m, lfo], name: None }).unwrap();
    }

    #[test]
    fn a_link_between_levels_and_a_cycle_through_a_component_are_refused() {
        let (mut h, [c, f, _, m, s]) = example_graph();
        let comp = h.apply(Command::Group { nodes: vec![f], name: None }).unwrap().created.unwrap();
        // c (root) -> m (root) via the component: f is inside, direct link refused.
        let r = h.apply(Command::Connect { from: (c, "output".into()), to: (f, "input".into()) });
        assert!(r.is_err());
        // Component output to its own upstream source: cycle.
        let r = h.apply(Command::Disconnect { from: (m, "output".into()), to: (s, "input".into()) });
        assert!(r.is_ok());
        let new_node = add_node(&mut h, "texture.mix", 0.0);
        h.apply(Command::Connect { from: (comp, "output".into()), to: (new_node, "a".into()) }).unwrap();
        let input = h.graph().inputs_of(comp)[0].name.clone();
        // c already feeds the component; linking new_node (downstream) to the component input: cycle.
        h.apply(Command::Disconnect { from: (c, "output".into()), to: (comp, input.clone()) }).unwrap();
        let r = h.apply(Command::Connect { from: (new_node, "output".into()), to: (comp, input) });
        assert_eq!(r.unwrap_err(), GraphError::Cycle);
    }

    #[test]
    fn renaming_a_port_renames_its_links_and_changing_its_type_is_checked() {
        let (mut h, [_, f, _, m, s]) = example_graph();
        let comp = h.apply(Command::Group { nodes: vec![f, m], name: None }).unwrap().created.unwrap();
        let port = h.graph().component_port(comp, "output", false).unwrap();
        h.apply(Command::RenameNode { node: port, name: "image".into() }).unwrap();
        assert!(h.graph().links().any(|l| l.from.node == comp && l.from.port == "image" && l.to.node == s));
        assert_eq!(h.graph().effective_inputs(s)["input"], m);
        h.undo().unwrap();
        assert!(h.graph().links().any(|l| l.from.node == comp && l.from.port == "output"));
        // Two ports of the same direction do not share the same name.
        let e: Vec<NodeId> = h.graph().children(Some(comp)).filter(|n| n.kind == KIND_INPUT).map(|n| n.id).collect();
        let name0 = h.graph().node(e[0]).unwrap().name.clone();
        assert!(h.apply(Command::RenameNode { node: e[1], name: name0 }).is_err());
        // A linked port does not change type if its links would become incompatible.
        let r = h.apply(Command::SetParam { node: port, param: PARAM_TYPE.into(), value: ParamValue::Int(1) });
        assert!(matches!(r, Err(GraphError::IncompatibleTypes { .. })));
        assert_eq!(h.graph().port_type(port), PortType::Texture);
        // A component port cannot be created at the root.
        assert_eq!(
            h.apply(Command::AddNode { kind: KIND_INPUT.into(), position: [0.0, 0.0], name: None }).unwrap_err(),
            GraphError::PortOutsideComponent
        );
    }

    #[test]
    fn exposing_and_hiding_a_parameter_undo_each_other() {
        let (mut h, [_, f, _, m, _]) = example_graph();
        let comp = h.apply(Command::Group { nodes: vec![f, m], name: None }).unwrap().created.unwrap();
        h.apply(Command::ExposeParam { component: comp, node: f, param: "radius".into(), name: Some("Flou".into()) }).unwrap();
        h.apply(Command::ExposeParam { component: comp, node: m, param: "factor".into(), name: None }).unwrap();
        let exp = h.graph().exposed_params(comp);
        assert_eq!(exp.iter().map(|e| e.0.as_str()).collect::<Vec<_>>(), vec!["Facteur", "Flou"]);
        assert!(h.apply(Command::ExposeParam { component: comp, node: f, param: "radius".into(), name: Some("Autre".into()) }).is_err());
        // A node outside the component cannot be exposed.
        let outside = h.graph().children(None).find(|n| n.kind == "texture.noise").unwrap().id;
        assert!(h.apply(Command::ExposeParam { component: comp, node: outside, param: "scale".into(), name: None }).is_err());
        h.apply(Command::HideParam { component: comp, name: "Flou".into() }).unwrap();
        assert_eq!(h.graph().exposed_params(comp).len(), 1);
        h.undo().unwrap();
        assert_eq!(h.graph().exposed_params(comp).len(), 2);
        h.undo().unwrap();
        h.undo().unwrap();
        assert!(h.graph().exposed_params(comp).is_empty());
    }

    #[test]
    fn removing_a_component_removes_its_content_and_undo_restores_it() {
        let (mut h, [_, f, _, m, s]) = example_graph();
        let comp = h.apply(Command::Group { nodes: vec![f, m], name: None }).unwrap().created.unwrap();
        // Nested component.
        let sub = h.apply(Command::Group { nodes: vec![f], name: Some("Sous".into()) }).unwrap().created.unwrap();
        assert_eq!(h.graph().parent_of(sub), Some(comp));
        let before = content(h.graph());
        h.apply(Command::RemoveNode { node: comp }).unwrap();
        assert!(h.graph().node(f).is_none() && h.graph().node(sub).is_none() && h.graph().node(m).is_none());
        assert!(h.graph().nodes().all(|n| n.parent.is_none()));
        h.undo().unwrap();
        assert_eq!(content(h.graph()), before);
        assert_eq!(h.graph().effective_inputs(s)["input"], m);
    }

    #[test]
    fn paths_address_nodes_inside_components() {
        let (mut h, [_, f, _, m, _]) = example_graph();
        let comp = h.apply(Command::Group { nodes: vec![f, m], name: Some("Effet".into()) }).unwrap().created.unwrap();
        let g = h.graph();
        assert_eq!(g.path(f).unwrap(), "Effet/Flou");
        assert_eq!(g.resolve_path("Effet/Flou").unwrap(), f);
        assert_eq!(g.resolve_path("Effet").unwrap(), comp);
        assert_eq!(g.resolve_path(&format!("Effet/#{}", m.0)).unwrap(), m);
        assert!(g.resolve_path("Effet/Inconnu").is_err());
        assert!(g.resolve_path("Flou").is_err());
        assert_eq!(g.ancestors(Some(comp)), vec![comp]);
        // Same names: the path takes the form name#id, which resolves.
        let other = h.apply(Command::AddNode { kind: "texture.noise".into(), position: [0.0, 0.0], name: Some("Effet".into()) }).unwrap().created.unwrap();
        let g = h.graph();
        assert!(matches!(g.resolve_path("Effet/Flou"), Err(GraphError::AmbiguousPath(_))));
        let ch = g.path(f).unwrap();
        assert_eq!(ch, format!("Effet#{}/Flou", comp.0));
        assert_eq!(g.resolve_path(&ch).unwrap(), f);
        assert_eq!(g.resolve_path(&g.path(other).unwrap()).unwrap(), other);
    }

    #[test]
    fn an_exported_then_imported_component_is_an_independent_copy() {
        let (mut h, [c, f, _, m, _]) = example_graph();
        let comp = h.apply(Command::Group { nodes: vec![f, m], name: Some("Effet".into()) }).unwrap().created.unwrap();
        h.apply(Command::ExposeParam { component: comp, node: f, param: "radius".into(), name: None }).unwrap();
        let file = h.graph().export_component(comp).unwrap();
        let reloaded = ComponentFile::from_json(&file.to_json()).unwrap();
        assert_eq!(reloaded, file);
        assert_eq!(reloaded.name(), "Effet");
        let (cmd, copy) = reloaded.import_command(h.graph(), [50.0, 900.0], None).unwrap();
        h.apply(cmd).unwrap();
        let g = h.graph();
        assert!(g.is_component(copy) && copy != comp);
        assert_eq!(g.node(copy).unwrap().position, [50.0, 900.0]);
        assert_eq!(g.inputs_of(copy), g.inputs_of(comp));
        assert_eq!(g.outputs_of(copy), g.outputs_of(comp));
        // Content recreated with new identifiers, internal links included.
        let internal = |c: NodeId| g.nodes().filter(|n| g.is_descendant(n.id, c)).count();
        assert_eq!(internal(copy), internal(comp));
        let blur2 = g.children(Some(copy)).find(|n| n.kind == "texture.blur").unwrap().id;
        let exp = g.exposed_params(copy);
        assert_eq!(exp.len(), 1);
        assert_eq!(exp[0].1, blur2);
        // Once linked, the copy follows its own content.
        let e = g.inputs_of(copy).into_iter().find(|p| g.component_port(copy, &p.name, true).is_some_and(|x| g.links().any(|l| l.from.node == x && l.to.node == blur2))).unwrap().name;
        h.apply(Command::Connect { from: (c, "output".into()), to: (copy, e) }).unwrap();
        assert_eq!(h.graph().effective_inputs(blur2)["input"], c);
        // Importing into a component: the imported component is nested in it.
        let (cmd, inside) = reloaded.import_command(h.graph(), [0.0, 0.0], Some(comp)).unwrap();
        h.apply(cmd).unwrap();
        assert_eq!(h.graph().parent_of(inside), Some(comp));
        // A file that is not a component is rejected.
        assert!(ComponentFile::from_json("{\"format\":\"autre\",\"version\":1,\"noeuds\":[],\"liens\":[]}").is_err());
    }

    #[test]
    fn serialization_stays_compatible() {
        // Without a component: no new field in the JSON (old files stay identical).
        let (mut h, [_, f, _, m, _]) = example_graph();
        let json = h.graph().to_json();
        assert!(!json.contains("\"parent\"") && !json.contains("\"exposes\""));
        // With components: identical round trip, structure revalidated on load.
        let comp = h.apply(Command::Group { nodes: vec![f, m], name: None }).unwrap().created.unwrap();
        h.apply(Command::ExposeParam { component: comp, node: f, param: "radius".into(), name: None }).unwrap();
        let json = h.graph().to_json();
        let reloaded = Graph::from_json(&json).unwrap();
        assert_eq!(&reloaded, h.graph());
        // A parent that is not a component is rejected on load.
        let broken = json.replace(&format!("\"parent\": {}", comp.0), &format!("\"parent\": {}", f.0));
        assert!(Graph::from_json(&broken).is_err());
    }
}
