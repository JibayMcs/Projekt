//! Which nodes the framing window shows and writes: the render node whose image is shown, and
//! the node whose camera parameters are written (the Camera 3D linked to the `camera` input of
//! the render node, otherwise the render node itself). Pure functions of the graph.

use projekt_graph::camera::{CameraKey, CameraSettings, CameraView, parse_path, parse_views};
use projekt_graph::{Command, Graph, NodeId, ParamValue, registry};

use super::camera::sanitize;

/// Render nodes with orbit camera parameters and a `camera` input.
pub const RENDER_KINDS: [&str; 3] = ["texture.render3d", "texture.relief3d", "texture.lidar"];
/// The Camera 3D node.
pub const CAMERA_KIND: &str = "channels.camera3d";
/// Input of the render nodes that takes the channels of a Camera 3D.
pub const CAMERA_INPUT: &str = "camera";

/// True for the nodes that get a framing window.
pub fn can_frame(kind: &str) -> bool {
    kind == CAMERA_KIND || RENDER_KINDS.contains(&kind)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    /// Render node shown in the window (`None`: a Camera 3D linked to no render node).
    pub render: Option<NodeId>,
    /// Node whose camera parameters are written.
    pub write: NodeId,
    /// The `camera` input of the render node is linked to a node that is not a Camera 3D: its
    /// channels override the parameters written.
    pub foreign_camera: bool,
}

impl Target {
    /// True when the written node is a Camera 3D (it has a trajectory).
    pub fn writes_camera(&self, graph: &Graph) -> bool {
        graph.node(self.write).is_some_and(|n| n.kind == CAMERA_KIND)
    }
}

fn kind_of(graph: &Graph, n: NodeId) -> Option<&str> {
    graph.node(n).map(|n| n.kind.as_str())
}

/// Node linked to the `camera` input of `render`.
fn camera_source(graph: &Graph, render: NodeId) -> Option<NodeId> {
    graph.links().find(|l| l.to.node == render && l.to.port == CAMERA_INPUT).map(|l| l.from.node)
}

/// First render node whose `camera` input is linked to `camera` (smallest id).
pub fn first_render_of(graph: &Graph, camera: NodeId) -> Option<NodeId> {
    graph
        .links()
        .filter(|l| l.from.node == camera && l.to.port == CAMERA_INPUT)
        .map(|l| l.to.node)
        .filter(|n| kind_of(graph, *n).is_some_and(|k| RENDER_KINDS.contains(&k)))
        .min()
}

/// Nodes of the window opened on `opened`; `None` if the node is gone or cannot be framed.
pub fn resolve(graph: &Graph, opened: NodeId) -> Option<Target> {
    let kind = kind_of(graph, opened)?;
    if kind == CAMERA_KIND {
        return Some(Target { render: first_render_of(graph, opened), write: opened, foreign_camera: false });
    }
    if !RENDER_KINDS.contains(&kind) {
        return None;
    }
    match camera_source(graph, opened) {
        Some(c) if kind_of(graph, c) == Some(CAMERA_KIND) => Some(Target { render: Some(opened), write: c, foreign_camera: false }),
        Some(_) => Some(Target { render: Some(opened), write: opened, foreign_camera: true }),
        None => Some(Target { render: Some(opened), write: opened, foreign_camera: false }),
    }
}

/// Camera parameters of `node` driven by a channel or an expression: they are not written.
pub fn bound_params(graph: &Graph, node: NodeId) -> Vec<&'static str> {
    let Some(n) = graph.node(node) else { return Vec::new() };
    CameraSettings::NAMES.into_iter().filter(|p| crate::binding::is_driven(n, p)).collect()
}

fn float_param(graph: &Graph, node: NodeId, param: &str) -> Option<f32> {
    let n = graph.node(node)?;
    let value = n.params.get(param).cloned().or_else(|| registry().get(&n.kind)?.param(param).map(|p| p.default.clone()))?;
    match value {
        ParamValue::Float(v) => Some(v),
        ParamValue::Int(v) => Some(v as f32),
        _ => None,
    }
}

fn text_param(graph: &Graph, node: NodeId, param: &str) -> String {
    match graph.node(node).and_then(|n| n.params.get(param)) {
        Some(ParamValue::Text(t)) => t.clone(),
        _ => String::new(),
    }
}

/// Camera settings held by the parameters of `node` (defaults for the missing ones).
pub fn read_settings(graph: &Graph, node: NodeId) -> CameraSettings {
    let d = CameraSettings::default();
    let mut values = d.values();
    for (v, name) in values.iter_mut().zip(CameraSettings::NAMES) {
        if let Some(x) = float_param(graph, node, name) {
            *v = x;
        }
    }
    let [azimuth, elevation, distance, fov, target_x, target_y, target_z, roll] = values;
    CameraSettings { azimuth, elevation, distance, fov, target_x, target_y, target_z, roll }
}

/// Keys of the trajectory of `node` (empty without a readable `path`).
pub fn read_path(graph: &Graph, node: NodeId) -> Result<Vec<CameraKey>, String> {
    parse_path(&text_param(graph, node, "path"))
}

/// Saved viewpoints of `node`.
pub fn read_views(graph: &Graph, node: NodeId) -> Result<Vec<CameraView>, String> {
    parse_views(&text_param(graph, node, "views"))
}

/// Command setting the camera parameters of `node` to `settings` (brought within bounds), the
/// `bound` ones excepted; `None` when nothing changes. Every unbound parameter is set, so that
/// the commands of one gesture, merged in a single history entry, undo all of them.
pub fn write_command(graph: &Graph, node: NodeId, settings: &CameraSettings, bound: &[&str]) -> Option<Command> {
    let current = read_settings(graph, node);
    let s = sanitize(settings);
    let free = |name: &&str| !bound.contains(name);
    let pairs: Vec<(&str, f32, f32)> =
        CameraSettings::NAMES.into_iter().zip(s.values().into_iter().zip(current.values())).map(|(n, (a, b))| (n, a, b)).filter(|(n, _, _)| free(n)).collect();
    if pairs.iter().all(|(_, new, old)| new == old) {
        return None;
    }
    Some(Command::Batch(pairs.into_iter().map(|(name, new, _)| Command::SetParam { node, param: name.into(), value: ParamValue::Float(new) }).collect()))
}

/// Command creating a Camera 3D set to `settings` with the trajectory `path`, next to `render`
/// (in the same component) and linked to its `camera` input: a single batch.
pub fn create_camera_command(graph: &Graph, render: NodeId, settings: &CameraSettings, path: &str) -> Option<Command> {
    let r = graph.node(render)?;
    let id = graph.next_node_id();
    let position = [r.position[0] - 240.0, r.position[1]];
    let mut cmds = vec![Command::AddNode { kind: CAMERA_KIND.into(), position, name: None }];
    if r.parent.is_some() {
        cmds.push(Command::Reparent { nodes: vec![id], parent: r.parent });
    }
    let s = sanitize(settings);
    for (name, v) in CameraSettings::NAMES.into_iter().zip(s.values()) {
        cmds.push(Command::SetParam { node: id, param: name.into(), value: ParamValue::Float(v) });
    }
    cmds.push(Command::SetParam { node: id, param: "path".into(), value: ParamValue::Text(path.into()) });
    cmds.push(Command::Connect { from: (id, "output".into()), to: (render, CAMERA_INPUT.into()) });
    Some(Command::Batch(cmds))
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Binding, History};

    fn add(h: &mut History, kind: &str) -> NodeId {
        let id = h.graph().next_node_id();
        h.apply(Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }).unwrap();
        id
    }

    fn link(h: &mut History, from: NodeId, to: NodeId) {
        h.apply(Command::Connect { from: (from, "output".into()), to: (to, CAMERA_INPUT.into()) }).unwrap();
    }

    #[test]
    fn framable_kinds() {
        for k in ["texture.render3d", "texture.relief3d", "texture.lidar", "channels.camera3d"] {
            assert!(can_frame(k), "{k}");
        }
        assert!(!can_frame("texture.noise"));
    }

    #[test]
    fn a_lone_render_node_is_written_itself() {
        let mut h = History::new(Graph::new());
        let r = add(&mut h, "texture.render3d");
        let t = resolve(h.graph(), r).unwrap();
        assert_eq!(t, Target { render: Some(r), write: r, foreign_camera: false });
        assert!(!t.writes_camera(h.graph()));
    }

    #[test]
    fn a_linked_camera_3d_is_written_from_the_render_node_and_from_itself() {
        let mut h = History::new(Graph::new());
        let c = add(&mut h, CAMERA_KIND);
        let r = add(&mut h, "texture.relief3d");
        let other = add(&mut h, "texture.lidar");
        link(&mut h, c, other);
        link(&mut h, c, r);
        let t = resolve(h.graph(), r).unwrap();
        assert_eq!(t, Target { render: Some(r), write: c, foreign_camera: false });
        assert!(t.writes_camera(h.graph()));
        // Opened on the camera: the first linked render node is shown.
        assert_eq!(resolve(h.graph(), c).unwrap(), Target { render: Some(r.min(other)), write: c, foreign_camera: false });
        // A camera linked to nothing.
        let lone = add(&mut h, CAMERA_KIND);
        assert_eq!(resolve(h.graph(), lone).unwrap().render, None);
    }

    #[test]
    fn a_bound_parameter_is_not_written() {
        let mut h = History::new(Graph::new());
        let r = add(&mut h, "texture.render3d");
        let lfo = add(&mut h, CAMERA_KIND);
        h.apply(Command::BindParam { node: r, param: "azimuth".into(), binding: Binding::new(lfo, "azimuth") }).unwrap();
        let bound = bound_params(h.graph(), r);
        assert_eq!(bound, vec!["azimuth"]);
        let s = CameraSettings { azimuth: 80.0, elevation: 5.0, ..read_settings(h.graph(), r) };
        let Some(Command::Batch(cmds)) = write_command(h.graph(), r, &s, &bound) else { panic!("a change") };
        assert_eq!(cmds.len(), CameraSettings::NAMES.len() - 1, "{cmds:?}");
        h.apply(Command::Batch(cmds)).unwrap();
        assert!(write_command(h.graph(), r, &s, &bound).is_none(), "nothing left to change");
        let read = read_settings(h.graph(), r);
        assert_eq!(read.elevation, 5.0);
        assert_eq!(read.azimuth, CameraSettings::default().azimuth);
    }

    #[test]
    fn creating_a_camera_is_one_undo_step() {
        let mut h = History::new(Graph::new());
        let r = add(&mut h, "texture.render3d");
        let s = CameraSettings { azimuth: 12.0, distance: 7.0, ..CameraSettings::default() };
        let cmd = create_camera_command(h.graph(), r, &s, "").unwrap();
        h.apply(cmd).unwrap();
        let t = resolve(h.graph(), r).unwrap();
        assert_ne!(t.write, r);
        assert_eq!(read_settings(h.graph(), t.write), sanitize(&s));
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), 1);
        assert_eq!(resolve(h.graph(), r).unwrap().write, r);
    }
}
