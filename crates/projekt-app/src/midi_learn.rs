//! MIDI Learn: waits for the next control a MIDI device sends, and turns it into the commands
//! that bind a setting to it. Built on the existing bindings: the setting is bound to the
//! channel `cc<N>` / `note<N>` of a `channels.midi_in` node, no second control system.
//!
//! [`MidiLearn`] is the reusable service (panels, performance view...): `arm`, then `poll` every
//! frame until it returns the message. [`plan`] is the pure part: message + parameter to commands.

use std::sync::mpsc::{Receiver, channel};

use projekt_engine::{MidiHeard, MidiListener};
use projekt_graph::{Binding, Command, Graph, History, NodeId, ParamDef, ParamKind, ParamValue};

/// Kind of the node that publishes the controls of a MIDI device.
pub const MIDI_KIND: &str = "channels.midi_in";

/// What the user is teaching: a binding key (parameter, or colour component) of a node.
pub type Target = (NodeId, String);

/// Service listening to every MIDI input device until the next control moves.
#[derive(Default)]
pub struct MidiLearn {
    listener: Option<MidiListener>,
    rx: Option<Receiver<MidiHeard>>,
    target: Option<Target>,
}

impl MidiLearn {
    /// Starts waiting for the next control; `wake` is called when it arrives (to repaint).
    /// `target` is kept for the caller (see [`MidiLearn::target`]). Re-lists the devices.
    pub fn arm(&mut self, target: Option<Target>, wake: impl Fn() + Send + Clone + 'static) {
        let (tx, rx) = channel();
        self.listener = Some(projekt_engine::midi_listen(move |heard| {
            let _ = tx.send(heard);
            wake();
        }));
        self.rx = Some(rx);
        self.target = target;
    }

    /// Stops waiting (Escape).
    pub fn cancel(&mut self) {
        self.listener = None;
        self.rx = None;
        self.target = None;
    }

    pub fn is_waiting(&self) -> bool {
        self.rx.is_some()
    }

    /// True while waiting for the setting `key` of `node`.
    pub fn is_waiting_for(&self, node: NodeId, key: &str) -> bool {
        self.is_waiting() && self.target.as_ref().is_some_and(|(n, k)| *n == node && k == key)
    }

    pub fn target(&self) -> Option<&Target> {
        self.target.as_ref()
    }

    /// The next control that moved, if any; the service then stops waiting.
    pub fn poll(&mut self) -> Option<(MidiHeard, Option<Target>)> {
        let heard = self.rx.as_ref()?.try_iter().next()?;
        let target = self.target.take();
        self.cancel();
        Some((heard, target))
    }
}

/// Name of the node created for a device.
pub fn node_name(device: &str) -> String {
    projekt_i18n::t!("midi_learn.node_name", device = device)
}

/// A `channels.midi_in` node of the level `level` listening to `device`.
pub fn find_midi_node(g: &Graph, level: Option<NodeId>, device: &str) -> Option<NodeId> {
    g.children(level)
        .find(|n| n.kind == MIDI_KIND && matches!(n.params.get("device"), Some(ParamValue::Text(d)) if d == device))
        .map(|n| n.id)
}

/// Binding of `p` (range of the parameter: scale, offset and clamp) to `channel` of `source`.
pub fn binding_for(p: &ParamDef, source: NodeId, channel: &str) -> Binding {
    let (min, max) = match (p.min, p.max) {
        (Some(a), Some(b)) => (a, b),
        _ if p.type_ == ParamKind::Color => (0.0, 1.0),
        (a, b) => (a.unwrap_or(0.0), b.unwrap_or(1.0)),
    };
    Binding { source, channel: channel.to_string(), scale: max - min, offset: min, range: Some([min, max]) }
}

/// Commands binding the setting `p` of `target` (for a colour component, `p.id` is the binding
/// key) to the control `heard`: the MIDI node of the device is reused, or created next to the
/// target and named after the device. A single batch, so a single undo.
pub fn plan(g: &Graph, target: NodeId, p: &ParamDef, heard: &MidiHeard) -> Result<Command, String> {
    let node = g.node(target).ok_or_else(|| projekt_i18n::t!("midi_learn.error.gone"))?;
    let level = g.parent_of(target);
    let channel = heard.control.channel_name();
    let mut cmds = Vec::new();
    let source = match find_midi_node(g, level, &heard.device) {
        Some(id) => id,
        None => {
            let id = g.next_node_id();
            let position = [node.position[0] - 260.0, node.position[1]];
            cmds.push(Command::AddNode { kind: MIDI_KIND.into(), position, name: Some(node_name(&heard.device)) });
            cmds.push(Command::SetParam { node: id, param: "device".into(), value: ParamValue::Text(heard.device.clone()) });
            if level.is_some() {
                cmds.push(Command::Reparent { nodes: vec![id], parent: level });
            }
            id
        }
    };
    cmds.push(Command::BindParam { node: target, param: p.id.clone(), binding: binding_for(p, source, &channel) });
    Ok(Command::Batch(cmds))
}

/// Applies the learning of `heard` for `target` (node, binding key) to the history.
pub fn finish(h: &mut History, target: &Target, heard: &MidiHeard) -> Result<(), String> {
    let (node, key) = target;
    let kind = h.graph().node(*node).map(|n| n.kind.clone()).ok_or_else(|| projekt_i18n::t!("midi_learn.error.gone"))?;
    let base = projekt_graph::split_binding_key(key).0;
    let mut p = projekt_graph::registry()
        .get(&kind)
        .and_then(|k| k.params.iter().find(|p| p.id == base).cloned())
        .ok_or_else(|| projekt_i18n::t!("midi_learn.error.gone"))?;
    p.id = key.clone();
    let cmd = plan(h.graph(), *node, &p, heard)?;
    crate::sync::apply(h, cmd, None).map(|_| ())
}

/// Entry of a menu that starts learning. `replaces`: the setting has an expression, whose place
/// the control takes.
pub fn menu_text(replaces: bool) -> String {
    if replaces { projekt_i18n::t!("midi_learn.menu.replace_expression") } else { projekt_i18n::t!("midi_learn.menu.learn") }
}

/// True if the binding reads a `channels.midi_in` node.
pub fn is_midi_binding(g: &Graph, b: &Binding) -> bool {
    g.node(b.source).is_some_and(|n| n.kind == MIDI_KIND)
}

/// Text of the MIDI indicator of a binding ("CC 21", "Note 60"), if it reads a control.
pub fn indicator(b: &Binding) -> Option<String> {
    if let Some(n) = b.channel.strip_prefix("cc").filter(|n| n.parse::<u8>().is_ok()) {
        return Some(format!("CC {n}"));
    }
    b.channel.strip_prefix("note").filter(|n| n.parse::<u8>().is_ok()).map(|n| format!("Note {n}"))
}

/// Alpha of the blinking of a setting waiting for MIDI, at time `t` seconds.
pub fn blink(t: f64) -> f32 {
    0.55 + 0.45 * ((t * 6.0).sin() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_engine::MidiControl;
    use projekt_graph::registry;

    fn add(h: &mut History, kind: &str) -> NodeId {
        h.apply(Command::AddNode { kind: kind.into(), position: [100.0, 50.0], name: None }).unwrap().created.unwrap()
    }

    fn param(kind: &str, ty: ParamKind) -> ParamDef {
        registry().get(kind).unwrap().params.iter().find(|p| p.type_ == ty && p.choices.is_empty()).unwrap().clone()
    }

    fn heard(device: &str, control: MidiControl) -> MidiHeard {
        MidiHeard { device: device.into(), channel: 1, control }
    }

    #[test]
    fn learning_creates_the_midi_node_and_binds_in_one_undo() {
        let mut h = History::new(Graph::new());
        let f = add(&mut h, "texture.noise");
        let p = param("texture.noise", ParamKind::Float);
        let before = h.graph().nodes().count();
        let cmd = plan(h.graph(), f, &p, &heard("Keystation 25:0", MidiControl::Cc(21))).unwrap();
        h.apply(cmd).unwrap();
        let g = h.graph();
        assert_eq!(g.nodes().count(), before + 1);
        let b = &g.node(f).unwrap().bindings[&p.id];
        let midi = g.node(b.source).unwrap();
        assert_eq!(midi.kind, MIDI_KIND);
        assert_eq!(midi.name, node_name("Keystation 25:0"));
        assert_eq!(midi.params["device"], ParamValue::Text("Keystation 25:0".into()));
        assert_eq!(b.channel, "cc21");
        let (min, max) = (p.min.unwrap_or(0.0), p.max.unwrap_or(1.0));
        assert_eq!(b.range, Some([min, max]));
        assert_eq!((b.scale, b.offset), (max - min, min));
        h.undo().unwrap();
        assert_eq!(h.graph().nodes().count(), before);
        assert!(h.graph().node(f).unwrap().bindings.is_empty());
    }

    #[test]
    fn the_midi_node_of_the_device_is_reused() {
        let mut h = History::new(Graph::new());
        let f = add(&mut h, "texture.noise");
        let p = param("texture.noise", ParamKind::Float);
        h.apply(plan(h.graph(), f, &p, &heard("Pad", MidiControl::Cc(1))).unwrap()).unwrap();
        let count = h.graph().nodes().count();
        let cmd = plan(h.graph(), f, &p, &heard("Pad", MidiControl::Note(36))).unwrap();
        assert!(matches!(&cmd, Command::Batch(v) if v.len() == 1 && matches!(v[0], Command::BindParam { .. })));
        h.apply(cmd).unwrap();
        assert_eq!(h.graph().nodes().count(), count);
        assert_eq!(h.graph().node(f).unwrap().bindings[&p.id].channel, "note36");
        // Another device gets its own node.
        h.apply(plan(h.graph(), f, &p, &heard("Other", MidiControl::Cc(2))).unwrap()).unwrap();
        assert_eq!(h.graph().nodes().count(), count + 1);
    }

    #[test]
    fn a_colour_component_is_learned_alone() {
        let mut h = History::new(Graph::new());
        let f = add(&mut h, "texture.color");
        let color = param("texture.color", ParamKind::Color);
        let key = projekt_graph::color_component_key(&color.id, 1);
        finish(&mut h, &(f, key.clone()), &heard("Pad", MidiControl::Cc(7))).unwrap();
        let bindings = &h.graph().node(f).unwrap().bindings;
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[&key].channel, "cc7");
        assert_eq!(bindings[&key].range, Some([0.0, 1.0]));
    }

    #[test]
    fn the_node_is_created_at_the_level_of_the_target() {
        let mut h = History::new(Graph::new());
        let f = add(&mut h, "texture.noise");
        let c = h.apply(Command::Group { nodes: vec![f], name: None }).unwrap().created.unwrap();
        let p = param("texture.noise", ParamKind::Float);
        h.apply(plan(h.graph(), f, &p, &heard("Pad", MidiControl::Cc(1))).unwrap()).unwrap();
        let b = &h.graph().node(f).unwrap().bindings[&p.id];
        assert_eq!(h.graph().parent_of(b.source), Some(c));
    }

    #[test]
    fn indicator_names_the_control() {
        let b = Binding::new(NodeId(1), "cc21");
        assert_eq!(indicator(&b).as_deref(), Some("CC 21"));
        assert_eq!(indicator(&Binding::new(NodeId(1), "note60")).as_deref(), Some("Note 60"));
        assert_eq!(indicator(&Binding::new(NodeId(1), "velocity")), None);
    }

    #[test]
    fn learning_over_an_expression_is_undone_at_once() {
        let mut h = History::new(Graph::new());
        let f = add(&mut h, "texture.noise");
        let expression = h.graph().parse_expression(f, "scale", "time * 2").unwrap();
        h.apply(Command::SetExpression { node: f, param: "scale".into(), expression }).unwrap();
        finish(&mut h, &(f, "scale".into()), &heard("Pad", MidiControl::Cc(7))).unwrap();
        assert!(h.graph().node(f).unwrap().expressions.is_empty());
        h.undo().unwrap();
        let node = h.graph().node(f).unwrap();
        assert!(node.bindings.is_empty());
        assert_eq!(node.expressions["scale"].text, "time * 2");
    }
}
