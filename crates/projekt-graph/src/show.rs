//! Presets and cues: the states of a show and the order they are played in.
//!
//! A [`Preset`] is a named snapshot of the parameter values of a set of nodes (a component and
//! its content, or a selection). A [`Cue`] recalls a preset with a fade of a given duration and
//! curve; the cues form an ordered list played with GO (next), back (previous) or by number.
//!
//! Both live in the project file under the `show` field, absent from old files and from projects
//! without presets. They are only changed through [`crate::Command`]s (capture, rename, reorder,
//! cue list), so every change is undoable.
//!
//! Recalling a preset writes its values to the graph in one undoable batch
//! ([`Graph::recall_commands`]); the fade itself is runtime state, outside the graph (see the
//! `cues` module of the engine): the in-between values are given to the engine as overrides,
//! frame after frame, without touching or copying the graph.
//!
//! Interpolation ([`interpolate`]): `Float`, `Vec2`, `Vec3` and `Color` values move linearly
//! along the shaped progress; `Int`, `Bool` and `Text` values switch at mid-fade (shaped progress
//! 0.5), so that a choice or a toggle changes once, in the middle of the transition.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::types::ParamValue;
use crate::{Graph, GraphError, NodeId, registry};

/// Stable id of a preset (increasing, never reused while the project is open).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PresetId(pub u64);

/// Values of a preset: parameter values by node.
pub type PresetValues = BTreeMap<NodeId, BTreeMap<String, ParamValue>>;

/// A named snapshot of parameter values.
///
/// A node removed from the graph after the capture, or a parameter its kind no longer has, is
/// kept in the preset but skipped when recalling it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: PresetId,
    pub name: String,
    /// Component the preset was captured from (absent: a selection of nodes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<NodeId>,
    /// Captured values, by node then by parameter id.
    #[serde(default)]
    pub values: PresetValues,
}

impl Preset {
    /// Number of parameter values of the preset.
    pub fn value_count(&self) -> usize {
        self.values.values().map(BTreeMap::len).sum()
    }

    fn validate(&self) -> Result<(), GraphError> {
        if self.name.trim().is_empty() {
            return Err(GraphError::EmptyName);
        }
        for v in self.values.values().flat_map(BTreeMap::values) {
            if !v.is_finite() {
                return Err(GraphError::NotFinite);
            }
        }
        Ok(())
    }
}

/// Shape of a fade: how the progress (0 to 1 in time) becomes the mix between the two states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FadeCurve {
    /// Constant speed.
    #[default]
    Linear,
    /// Slow start and slow end (smoothstep).
    Smooth,
    /// Slow start, fast end.
    EaseIn,
    /// Fast start, slow end.
    EaseOut,
}

impl FadeCurve {
    /// Every curve, in the order of the interface.
    pub const ALL: [FadeCurve; 4] = [FadeCurve::Linear, FadeCurve::Smooth, FadeCurve::EaseIn, FadeCurve::EaseOut];

    /// Shapes a progress in 0..1 (clamped); 0 and 1 stay in place.
    pub fn apply(self, x: f32) -> f32 {
        let x = if x.is_nan() { 1.0 } else { x.clamp(0.0, 1.0) };
        match self {
            Self::Linear => x,
            Self::Smooth => x * x * (3.0 - 2.0 * x),
            Self::EaseIn => x * x,
            Self::EaseOut => 1.0 - (1.0 - x) * (1.0 - x),
        }
    }

    /// Name used in the file and by the MCP (`linear`, `smooth`, `ease_in`, `ease_out`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Smooth => "smooth",
            Self::EaseIn => "ease_in",
            Self::EaseOut => "ease_out",
        }
    }

    /// Curve of a name given by [`FadeCurve::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }
}

/// One step of the cue list: a preset recalled with a fade.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cue {
    pub preset: PresetId,
    /// Fade duration in seconds (0: cut), between 0 and [`Cue::FADE_MAX`].
    #[serde(default)]
    pub fade: f32,
    #[serde(default)]
    pub curve: FadeCurve,
    /// Optional label of the cue (empty: the name of the preset is shown).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

impl Cue {
    /// Longest fade, in seconds.
    pub const FADE_MAX: f32 = 3600.0;

    pub fn new(preset: PresetId, fade: f32, curve: FadeCurve) -> Self {
        Self { preset, fade, curve, label: String::new() }
    }

    fn validate(&self, show: &Show) -> Result<(), GraphError> {
        if !self.fade.is_finite() {
            return Err(GraphError::NotFinite);
        }
        if !(0.0..=Self::FADE_MAX).contains(&self.fade) {
            return Err(GraphError::InvalidFade(self.fade));
        }
        if show.preset(self.preset).is_none() {
            return Err(GraphError::UnknownPreset(self.preset));
        }
        Ok(())
    }
}

/// Presets and cue list of a project (`show` field of the file).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Show {
    /// Presets, in the order of the interface.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) presets: Vec<Preset>,
    /// Cue list, played in this order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) cues: Vec<Cue>,
    #[serde(default = "one")]
    pub(crate) next_preset: u64,
}

fn one() -> u64 {
    1
}

impl Default for Show {
    fn default() -> Self {
        Self { presets: Vec::new(), cues: Vec::new(), next_preset: 1 }
    }
}

impl Show {
    /// True if there is neither preset nor cue (the file then has no `show` field).
    pub fn is_empty(&self) -> bool {
        self.presets.is_empty() && self.cues.is_empty()
    }

    pub fn presets(&self) -> &[Preset] {
        &self.presets
    }

    pub fn cues(&self) -> &[Cue] {
        &self.cues
    }

    pub fn preset(&self, id: PresetId) -> Option<&Preset> {
        self.presets.iter().find(|p| p.id == id)
    }

    /// Position of a preset in the list.
    pub fn preset_index(&self, id: PresetId) -> Option<usize> {
        self.presets.iter().position(|p| p.id == id)
    }

    /// First preset with this name.
    pub fn preset_named(&self, name: &str) -> Option<&Preset> {
        self.presets.iter().find(|p| p.name == name)
    }

    /// Id the next captured preset will get.
    pub fn next_preset_id(&self) -> PresetId {
        PresetId(self.next_preset)
    }

    /// Checks a loaded show: unique ids below the counter, valid presets and cues.
    pub(crate) fn validate(&self) -> Result<(), GraphError> {
        let mut seen = std::collections::BTreeSet::new();
        for p in &self.presets {
            if !seen.insert(p.id) || p.id.0 >= self.next_preset {
                return Err(GraphError::InconsistentPreset(p.id));
            }
            p.validate()?;
        }
        for c in &self.cues {
            c.validate(self)?;
        }
        Ok(())
    }
}

/// Value between `from` (mix 0) and `to` (mix 1): `Float`, `Vec2`, `Vec3`, `Color` and `Points` of
/// the same length move linearly (`Points` of different lengths switch at the end of the fade); `Int`, `Bool` and `Text` switch at mid-fade (mix 0.5 and over gives `to`). Two
/// values of different kinds also switch at mid-fade.
pub fn interpolate(from: &ParamValue, to: &ParamValue, mix: f32) -> ParamValue {
    let k = if mix.is_nan() { 1.0 } else { mix.clamp(0.0, 1.0) };
    let lerp = |a: f32, b: f32| a + (b - a) * k;
    fn each<const N: usize>(a: &[f32; N], b: &[f32; N], f: impl Fn(f32, f32) -> f32) -> [f32; N] {
        std::array::from_fn(|i| f(a[i], b[i]))
    }
    match (from, to) {
        (ParamValue::Float(a), ParamValue::Float(b)) => ParamValue::Float(lerp(*a, *b)),
        (ParamValue::Vec2(a), ParamValue::Vec2(b)) => ParamValue::Vec2(each(a, b, lerp)),
        (ParamValue::Vec3(a), ParamValue::Vec3(b)) => ParamValue::Vec3(each(a, b, lerp)),
        (ParamValue::Color(a), ParamValue::Color(b)) => ParamValue::Color(each(a, b, lerp)),
        (ParamValue::Points(a), ParamValue::Points(b)) if a.len() == b.len() => {
            ParamValue::Points(a.iter().zip(b).map(|(a, b)| each(a, b, lerp)).collect())
        }
        // Lists of different lengths cannot be matched point to point: switch at the end.
        (ParamValue::Points(_), ParamValue::Points(_)) => {
            if k < 1.0 {
                from.clone()
            } else {
                to.clone()
            }
        }
        _ => {
            if k < 0.5 {
                from.clone()
            } else {
                to.clone()
            }
        }
    }
}

impl Graph {
    /// Presets and cue list of the project.
    pub fn show(&self) -> &Show {
        &self.show
    }

    /// Current parameter values of `nodes`: a component brings the values of every node it
    /// contains (at any depth); structural nodes (components, ports) have none of their own.
    /// Unknown nodes are skipped.
    pub fn capture_values(&self, nodes: &[NodeId]) -> PresetValues {
        let mut out = PresetValues::new();
        let mut stack: Vec<NodeId> = nodes.to_vec();
        while let Some(id) = stack.pop() {
            let Some(n) = self.nodes.get(&id) else { continue };
            if self.is_component(id) {
                stack.extend(self.children(Some(id)).map(|c| c.id));
            }
            if self.is_structural(id) || n.params.is_empty() {
                continue;
            }
            out.insert(id, n.params.clone());
        }
        out
    }

    /// Commands that give the nodes the values of a preset: one `SetParam` per value that
    /// differs from the current one, skipping the nodes that no longer exist and the values their
    /// kind rejects (unknown parameter, other type, out of range).
    pub fn recall_commands(&self, preset: PresetId) -> Result<Vec<crate::Command>, GraphError> {
        let p = self.show.preset(preset).ok_or(GraphError::UnknownPreset(preset))?;
        Ok(self.recall_values(&p.values).into_iter().map(|(node, param, _, value)| crate::Command::SetParam { node, param, value }).collect())
    }

    /// Values of `values` that would change the graph, as `(node, parameter, current, target)`,
    /// with the same filtering as [`Graph::recall_commands`].
    pub fn recall_values(&self, values: &PresetValues) -> Vec<(NodeId, String, ParamValue, ParamValue)> {
        let mut out = Vec::new();
        for (id, params) in values {
            let Some(n) = self.nodes.get(id) else { continue };
            let Some(def) = registry().get(&n.kind) else { continue };
            for (param, value) in params {
                let Some(pd) = def.param(param) else { continue };
                if pd.validate(value).is_err() {
                    continue;
                }
                let current = n.params.get(param).cloned().unwrap_or_else(|| pd.default.clone());
                if current != *value {
                    out.push((*id, param.clone(), current, value.clone()));
                }
            }
        }
        out
    }

    /// Executes a show command (see [`crate::Command`]): forward form, inverse, touched nodes.
    pub(crate) fn exec_show(&mut self, cmd: crate::Command) -> Result<(crate::Command, crate::Command, Vec<NodeId>), GraphError> {
        use crate::Command as C;
        Ok(match cmd {
            C::CapturePreset { name, nodes } => {
                if nodes.is_empty() {
                    return Err(GraphError::EmptySelection);
                }
                for n in &nodes {
                    if !self.nodes.contains_key(n) {
                        return Err(GraphError::UnknownNode(*n));
                    }
                }
                let component = match nodes.as_slice() {
                    [c] if self.is_component(*c) => Some(*c),
                    _ => None,
                };
                let preset = Preset { id: PresetId(self.show.next_preset), name, component, values: self.capture_values(&nodes) };
                let index = self.show.presets.len();
                self.exec_show(C::RestorePreset { preset, index })?
            }
            C::RestorePreset { preset, index } => {
                preset.validate()?;
                if self.show.preset(preset.id).is_some() {
                    return Err(GraphError::PresetExists(preset.id));
                }
                let id = preset.id;
                self.show.next_preset = self.show.next_preset.max(id.0 + 1);
                let index = index.min(self.show.presets.len());
                self.show.presets.insert(index, preset.clone());
                (C::RestorePreset { preset, index }, C::RemovePreset { id }, vec![])
            }
            C::RemovePreset { id } => {
                let index = self.show.preset_index(id).ok_or(GraphError::UnknownPreset(id))?;
                let preset = self.show.presets.remove(index);
                let restore = C::RestorePreset { preset, index };
                // Cues of the preset go with it, and come back on undo.
                let inverse = if self.show.cues.iter().any(|c| c.preset == id) {
                    let previous = self.show.cues.clone();
                    self.show.cues.retain(|c| c.preset != id);
                    C::Batch(vec![restore, C::SetCues { cues: previous }])
                } else {
                    restore
                };
                (C::RemovePreset { id }, inverse, vec![])
            }
            C::UpdatePreset { preset } => {
                preset.validate()?;
                let index = self.show.preset_index(preset.id).ok_or(GraphError::UnknownPreset(preset.id))?;
                let previous = std::mem::replace(&mut self.show.presets[index], preset.clone());
                (C::UpdatePreset { preset }, C::UpdatePreset { preset: previous }, vec![])
            }
            C::MovePreset { id, index } => {
                let from = self.show.preset_index(id).ok_or(GraphError::UnknownPreset(id))?;
                let p = self.show.presets.remove(from);
                let to = index.min(self.show.presets.len());
                self.show.presets.insert(to, p);
                (C::MovePreset { id, index: to }, C::MovePreset { id, index: from }, vec![])
            }
            C::SetCues { cues } => {
                for c in &cues {
                    c.validate(&self.show)?;
                }
                let previous = std::mem::replace(&mut self.show.cues, cues.clone());
                (C::SetCues { cues }, C::SetCues { cues: previous }, vec![])
            }
            other => unreachable!("not a show command: {other:?}"),
        })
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

    fn value(h: &History, node: NodeId, param: &str) -> ParamValue {
        h.graph().node(node).unwrap().params[param].clone()
    }

    /// Two nodes: a counter (Float, Int, Bool, Text) and a solid color (Color).
    fn scene() -> (History, NodeId, NodeId) {
        let mut h = History::new(Graph::new());
        let counter = add(&mut h, "channels.counter");
        let color = add(&mut h, "texture.color");
        (h, counter, color)
    }

    #[test]
    fn a_project_without_show_loads_and_saves_without_the_field() {
        let (h, _, _) = scene();
        let json = h.graph().to_json();
        assert!(!json.contains("\"show\""), "{json}");
        let g = Graph::from_json(&json).unwrap();
        assert!(g.show().is_empty());
        assert_eq!(g.show().next_preset_id(), PresetId(1));
    }

    #[test]
    fn capture_saves_and_reloads() {
        let (mut h, counter, color) = scene();
        set(&mut h, counter, "threshold", ParamValue::Float(0.25));
        h.apply(Command::CapturePreset { name: "A".into(), nodes: vec![counter, color] }).unwrap();
        let id = h.graph().show().presets()[0].id;
        h.apply(Command::SetCues { cues: vec![Cue::new(id, 2.5, FadeCurve::Smooth)] }).unwrap();
        let json = h.graph().to_json();
        assert!(json.contains("\"show\""));
        let g = Graph::from_json(&json).unwrap();
        assert_eq!(g, *h.graph());
        let p = &g.show().presets()[0];
        assert_eq!(p.name, "A");
        assert_eq!(p.values[&counter]["threshold"], ParamValue::Float(0.25));
        assert_eq!(p.values[&color]["color"], ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        assert_eq!(g.show().cues()[0].curve, FadeCurve::Smooth);
        assert_eq!(g.show().next_preset_id(), PresetId(2));
    }

    #[test]
    fn a_component_brings_its_content() {
        let (mut h, counter, color) = scene();
        let c = h.apply(Command::Group { nodes: vec![counter, color], name: None }).unwrap().created.unwrap();
        h.apply(Command::CapturePreset { name: "C".into(), nodes: vec![c] }).unwrap();
        let p = &h.graph().show().presets()[0];
        assert_eq!(p.component, Some(c));
        assert!(p.values.contains_key(&counter) && p.values.contains_key(&color));
        assert!(!p.values.contains_key(&c));
    }

    #[test]
    fn show_commands_are_undoable() {
        let (mut h, counter, _) = scene();
        let empty = h.graph().clone();
        h.apply(Command::CapturePreset { name: "A".into(), nodes: vec![counter] }).unwrap();
        h.apply(Command::CapturePreset { name: "B".into(), nodes: vec![counter] }).unwrap();
        let (a, b) = (PresetId(1), PresetId(2));
        h.apply(Command::SetCues { cues: vec![Cue::new(a, 1.0, FadeCurve::Linear), Cue::new(b, 0.0, FadeCurve::EaseIn)] }).unwrap();
        h.apply(Command::MovePreset { id: b, index: 0 }).unwrap();
        assert_eq!(h.graph().show().presets()[0].id, b);
        let mut renamed = h.graph().show().preset(a).unwrap().clone();
        renamed.name = "A2".into();
        h.apply(Command::UpdatePreset { preset: renamed }).unwrap();
        let full = h.graph().clone();
        // Removing a preset takes its cues; undo brings both back.
        h.apply(Command::RemovePreset { id: a }).unwrap();
        assert_eq!(h.graph().show().cues().len(), 1);
        h.undo().unwrap();
        assert_eq!(*h.graph(), full);
        while h.can_undo() && !h.graph().show().presets().is_empty() {
            h.undo().unwrap();
        }
        assert!(h.graph().show().is_empty());
        // Ids are never reused: the counter does not go back.
        assert_eq!(h.graph().show().next_preset_id(), PresetId(3));
        assert_eq!(h.graph().nodes().collect::<Vec<_>>(), empty.nodes().collect::<Vec<_>>());
        while h.can_redo() {
            h.redo().unwrap();
        }
        // Everything replayed, the removal of A included.
        assert_eq!(h.graph().show().presets().len(), 1);
        assert_eq!(h.graph().show().cues(), &full.show().cues()[1..]);
        h.undo().unwrap();
        assert_eq!(h.graph().show(), full.show());
        assert_eq!(h.graph().show().preset(a).unwrap().name, "A2");
    }

    #[test]
    fn invalid_show_commands_are_refused() {
        let (mut h, counter, _) = scene();
        assert!(h.apply(Command::CapturePreset { name: "A".into(), nodes: vec![] }).is_err());
        assert!(h.apply(Command::CapturePreset { name: " ".into(), nodes: vec![counter] }).is_err());
        assert!(h.apply(Command::CapturePreset { name: "A".into(), nodes: vec![NodeId(99)] }).is_err());
        assert!(h.apply(Command::SetCues { cues: vec![Cue::new(PresetId(7), 1.0, FadeCurve::Linear)] }).is_err());
        h.apply(Command::CapturePreset { name: "A".into(), nodes: vec![counter] }).unwrap();
        for fade in [-1.0, f32::NAN, Cue::FADE_MAX + 1.0] {
            assert!(h.apply(Command::SetCues { cues: vec![Cue::new(PresetId(1), fade, FadeCurve::Linear)] }).is_err());
        }
        assert!(h.apply(Command::RemovePreset { id: PresetId(5) }).is_err());
    }

    #[test]
    fn a_broken_show_is_refused_at_load() {
        let (mut h, counter, _) = scene();
        h.apply(Command::CapturePreset { name: "A".into(), nodes: vec![counter] }).unwrap();
        let json = h.graph().to_json();
        let bad = json.replace("\"next_preset\": 2", "\"next_preset\": 1");
        assert!(matches!(Graph::from_json(&bad), Err(GraphError::InconsistentPreset(_))));
    }

    #[test]
    fn recall_writes_the_values_in_one_undoable_step() {
        let (mut h, counter, color) = scene();
        h.apply(Command::CapturePreset { name: "A".into(), nodes: vec![counter, color] }).unwrap();
        set(&mut h, counter, "threshold", ParamValue::Float(0.9));
        set(&mut h, counter, "modulo", ParamValue::Int(4));
        set(&mut h, color, "color", ParamValue::Color([1.0, 0.5, 0.0, 1.0]));
        let changed = h.graph().clone();
        let cmds = h.graph().recall_commands(PresetId(1)).unwrap();
        assert_eq!(cmds.len(), 3, "only the values that differ");
        h.apply_batch(cmds).unwrap();
        assert_eq!(value(&h, counter, "threshold"), ParamValue::Float(0.5));
        assert_eq!(value(&h, counter, "modulo"), ParamValue::Int(0));
        h.undo().unwrap();
        assert_eq!(*h.graph(), changed);
        // A removed node is skipped.
        h.apply(Command::RemoveNode { node: color }).unwrap();
        assert_eq!(h.graph().recall_commands(PresetId(1)).unwrap().len(), 2);
        assert!(h.graph().recall_commands(PresetId(9)).is_err());
    }

    #[test]
    fn interpolation_of_each_kind() {
        use ParamValue::*;
        assert_eq!(interpolate(&Float(0.0), &Float(2.0), 0.25), Float(0.5));
        assert_eq!(interpolate(&Vec2([0.0, 4.0]), &Vec2([2.0, 0.0]), 0.5), Vec2([1.0, 2.0]));
        assert_eq!(interpolate(&Vec3([0.0; 3]), &Vec3([1.0; 3]), 1.0), Vec3([1.0; 3]));
    let a = ParamValue::Points(vec![[0.0, 0.0], [1.0, 1.0]]);
    let b = ParamValue::Points(vec![[1.0, 0.0], [1.0, 0.0]]);
    assert_eq!(interpolate(&a, &b, 0.5), ParamValue::Points(vec![[0.5, 0.0], [1.0, 0.5]]));
    let longer = ParamValue::Points(vec![[0.0; 2]; 3]);
    assert_eq!(interpolate(&a, &longer, 0.9), a);
    assert_eq!(interpolate(&a, &longer, 1.0), longer);
        assert_eq!(interpolate(&Color([0.0; 4]), &Color([1.0, 0.5, 0.0, 1.0]), 0.5), Color([0.5, 0.25, 0.0, 0.5]));
        // Discrete values switch at mid-fade.
        assert_eq!(interpolate(&Int(1), &Int(5), 0.49), Int(1));
        assert_eq!(interpolate(&Int(1), &Int(5), 0.5), Int(5));
        assert_eq!(interpolate(&Bool(false), &Bool(true), 0.2), Bool(false));
        assert_eq!(interpolate(&Text("a".into()), &Text("b".into()), 0.8), Text("b".into()));
        // Outside 0..1: clamped.
        assert_eq!(interpolate(&Float(0.0), &Float(1.0), 3.0), Float(1.0));
        assert_eq!(interpolate(&Float(0.0), &Float(1.0), -3.0), Float(0.0));
    }

    #[test]
    fn curves_keep_their_ends_and_names() {
        for c in FadeCurve::ALL {
            assert_eq!(c.apply(0.0), 0.0);
            assert_eq!(c.apply(1.0), 1.0);
            assert!(c.apply(0.5) > 0.0 && c.apply(0.5) < 1.0);
            assert_eq!(FadeCurve::from_name(c.name()), Some(c));
        }
        assert!(FadeCurve::EaseIn.apply(0.5) < 0.5 && FadeCurve::EaseOut.apply(0.5) > 0.5);
        assert_eq!(FadeCurve::Smooth.apply(0.5), 0.5);
    }
}
