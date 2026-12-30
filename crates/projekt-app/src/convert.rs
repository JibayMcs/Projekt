//! Default converters inserted when a wire joins two ports of different types.
//! Pure logic, no window.

use projekt_graph::{Command, Graph, Node, NodeId, PortType, registry};

/// Converter node of a pair of types: its registry id, `None` if the pair has none.
pub fn default_converter(from: PortType, to: PortType) -> Option<&'static str> {
    match (from, to) {
        (PortType::Texture, PortType::Channels) => Some("texture.to_channels"),
        (PortType::Channels, PortType::Texture) => Some("channels.to_texture"),
        (PortType::Geometry, PortType::Texture) => Some("texture.render3d"),
        _ => None,
    }
}

/// Ports of the converter of a pair: (input, output) names.
fn converter_ports(id: &str) -> (&'static str, &'static str) {
    match id {
        "texture.render3d" => ("object1", "output"),
        _ => ("input", "output"),
    }
}

/// A wire from an output of type `from` may end on an input of type `to`: same type or converter.
pub fn accepts(from: PortType, to: PortType) -> bool {
    from == to || default_converter(from, to).is_some()
}

/// Message of a refused pair (no converter): why, and what to do instead.
pub fn refusal(from: PortType, to: PortType) -> String {
    let (f, t) = (crate::theme::name_type(from), crate::theme::name_type(to));
    match (from, to) {
        (PortType::Texture, PortType::Geometry) => projekt_i18n::t!("error.convert.texture_to_geometry"),
        (PortType::Channels, PortType::Geometry) => projekt_i18n::t!("error.convert.channels_to_geometry"),
        (PortType::Geometry, PortType::Channels) => projekt_i18n::t!("error.convert.geometry_to_channels"),
        _ => projekt_i18n::t!("error.convert.generic", from = f, to = t),
    }
}

/// Middle of two nodes, in the graph frame.
pub fn middle(g: &Graph, a: NodeId, b: NodeId) -> [f32; 2] {
    let (pa, pb) = (g.node(a).map_or([0.0; 2], |n| n.position), g.node(b).map_or([0.0; 2], |n| n.position));
    [(pa[0] + pb[0]) / 2.0, (pa[1] + pb[1]) / 2.0]
}

/// Type of an output / input port of a node.
pub fn output_type(g: &Graph, node: NodeId, port: &str) -> Option<PortType> {
    g.outputs_of(node).into_iter().find(|p| p.name == port).map(|p| p.type_)
}

pub fn input_type(g: &Graph, node: NodeId, port: &str) -> Option<PortType> {
    g.inputs_of(node).into_iter().find(|p| p.name == port).map(|p| p.type_)
}

/// Single batch joining output `from` to input `to` through the default converter, placed at
/// `position` at the level of the source. A link already on the input is replaced. `None` if the
/// ports are unknown or their types have no converter. Also returns the id of the new node.
pub fn command_convert(g: &Graph, from: (NodeId, &str), to: (NodeId, &str), position: [f32; 2]) -> Option<(Command, NodeId)> {
    let (tf, tt) = (output_type(g, from.0, from.1)?, input_type(g, to.0, to.1)?);
    let kind = default_converter(tf, tt)?;
    let def = registry().get(kind)?;
    let (input, output) = converter_ports(kind);
    let id = g.next_node_id();
    let node = Node {
        id,
        kind: kind.into(),
        name: def.label.clone(),
        position,
        params: def.params.iter().map(|p| (p.id.clone(), p.default.clone())).collect(),
        bindings: Default::default(),
        expressions: Default::default(),
        parent: g.parent_of(from.0),
        exposed: Default::default(),
        size: None,
    };
    let mut cmds = Vec::new();
    if let Some(l) = g.links().find(|l| l.to.node == to.0 && l.to.port == to.1) {
        cmds.push(Command::Disconnect { from: (l.from.node, l.from.port.clone()), to: (to.0, to.1.to_string()) });
    }
    cmds.push(Command::RestoreNode { node, links: vec![] });
    cmds.push(Command::Connect { from: (from.0, from.1.to_string()), to: (id, input.into()) });
    cmds.push(Command::Connect { from: (id, output.into()), to: (to.0, to.1.to_string()) });
    Some((Command::Batch(cmds), id))
}

/// Tooltip lines of a port: the converters reachable from it. An output of type `t` lists the
/// inputs it converts to, an input lists the outputs converting to it.
pub fn converter_lines(type_: PortType, is_input: bool) -> Vec<String> {
    const ALL: [PortType; 4] = [PortType::Texture, PortType::Channels, PortType::Geometry, PortType::Value];
    ALL.into_iter()
        .filter_map(|other| {
            let (from, to) = if is_input { (other, type_) } else { (type_, other) };
            let label = registry().get(default_converter(from, to)?)?.label.clone();
            let (from, to) = (crate::theme::name_type(from), crate::theme::name_type(to));
            Some(if is_input {
                projekt_i18n::t!("port.tooltip.convert_in", from = from, converter = label)
            } else {
                projekt_i18n::t!("port.tooltip.convert_out", to = to, converter = label)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use projekt_graph::History;

    use super::*;
    use crate::sync::apply;

    fn add(h: &mut History, kind: &str, x: f32) -> NodeId {
        apply(h, Command::AddNode { kind: kind.into(), position: [x, 0.0], name: None }, None).unwrap().unwrap()
    }

    #[test]
    fn the_table_covers_the_three_pairs() {
        assert_eq!(default_converter(PortType::Texture, PortType::Channels), Some("texture.to_channels"));
        assert_eq!(default_converter(PortType::Channels, PortType::Texture), Some("channels.to_texture"));
        assert_eq!(default_converter(PortType::Geometry, PortType::Texture), Some("texture.render3d"));
        assert_eq!(default_converter(PortType::Texture, PortType::Geometry), None);
        assert_eq!(default_converter(PortType::Value, PortType::Texture), None);
        assert!(accepts(PortType::Value, PortType::Value));
        assert!(!accepts(PortType::Channels, PortType::Geometry));
        for (a, b) in [(PortType::Texture, PortType::Channels), (PortType::Channels, PortType::Texture), (PortType::Geometry, PortType::Texture)] {
            let id = default_converter(a, b).unwrap();
            let def = registry().get(id).unwrap();
            let (i, o) = converter_ports(id);
            assert_eq!(def.inputs.iter().find(|p| p.name == i).unwrap().type_, a);
            assert_eq!(def.outputs.iter().find(|p| p.name == o).unwrap().type_, b);
        }
    }

    #[test]
    fn a_texture_to_channels_wire_inserts_a_converter_in_one_step() {
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.noise", 0.0);
        let b = add(&mut h, "channels.to_texture", 400.0);
        let (cmd, new) = command_convert(h.graph(), (a, "output"), (b, "input"), middle(h.graph(), a, b)).unwrap();
        let before = h.graph().nodes().count();
        apply(&mut h, cmd, None).unwrap();
        let n = h.graph().node(new).unwrap();
        assert_eq!((n.kind.as_str(), n.position), ("texture.to_channels", [200.0, 0.0]));
        assert_eq!(n.name, registry().get("texture.to_channels").unwrap().label);
        assert!(h.graph().links().any(|l| l.from.node == a && l.to.node == new));
        assert!(h.graph().links().any(|l| l.from.node == new && l.to.node == b));
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), before);
        assert_eq!(h.graph().links().count(), 0);
    }

    #[test]
    fn the_other_converters_and_the_replaced_link() {
        let mut h = History::new(Graph::new());
        let noise = add(&mut h, "texture.noise", 0.0);
        let out = add(&mut h, "output.screen", 400.0);
        let c = crate::sync::command_connect(h.graph(), (noise, "output"), (out, "input"));
        apply(&mut h, c, None).unwrap();
        // The input is already linked: the converter replaces that link.
        let g = add(&mut h, "geometry.light", 0.0);
        let (c, n) = command_convert(h.graph(), (g, "output"), (out, "input"), [100.0, 0.0]).unwrap();
        apply(&mut h, c, None).unwrap();
        assert_eq!(h.graph().node(n).unwrap().kind, "texture.render3d");
        assert_eq!(h.graph().links().filter(|l| l.to.node == out).count(), 1);
        assert!(!h.graph().links().any(|l| l.from.node == noise));
        h.undo().unwrap();
        assert!(h.graph().links().any(|l| l.from.node == noise && l.to.node == out));
        let (c, n) = command_convert(h.graph(), (g, "output"), (out, "input"), [100.0, 0.0]).unwrap();
        apply(&mut h, c, None).unwrap();
        assert!(h.graph().links().any(|l| l.from.node == n && l.to.node == out));
        assert!(h.graph().links().any(|l| l.from.node == g && l.to.node == n && l.to.port == "object1"));
    }

    #[test]
    fn a_pair_without_converter_gives_none_and_a_useful_refusal() {
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.noise", 0.0);
        let m = add(&mut h, "geometry.material", 300.0);
        assert!(command_convert(h.graph(), (a, "output"), (m, "geometry"), [0.0, 0.0]).is_none());
        let text = refusal(PortType::Texture, PortType::Geometry);
        assert!(text.contains("color") && text.contains("Matériau"), "{text}");
        let generic = refusal(PortType::Value, PortType::Texture);
        assert!(generic.contains("Valeur") && generic.contains("Texture"), "{generic}");
        assert!(!text.contains("Geometry"));
    }

    #[test]
    fn a_cycle_is_refused_and_leaves_the_graph_alone() {
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.to_channels", 0.0);
        let b = add(&mut h, "channels.to_texture", 300.0);
        let c = crate::sync::command_connect(h.graph(), (a, "output"), (b, "input"));
        apply(&mut h, c, None).unwrap();
        // b (texture out) back to a (texture in) is fine type-wise; b -> a through nothing.
        let c = crate::sync::command_connect(h.graph(), (b, "output"), (a, "input"));
        assert!(apply(&mut h, c, None).is_err());
    }

    #[test]
    fn tooltip_lines_name_the_converter() {
        let lines = converter_lines(PortType::Texture, false);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("Canaux"), "{}", lines[0]);
        assert!(converter_lines(PortType::Value, false).is_empty());
    }
}
