//! Control panels: pages of widgets (faders, knobs, buttons, preset pads...) that drive the
//! project without the node editor.
//!
//! A [`Panel`] is a grid of `columns` columns holding [`Widget`]s, each one placed at a `cell`
//! and covering a `span` of cells. A widget may have a [`WidgetTarget`] (a parameter for the
//! controls, a preset for a pad) and a [`MidiTrigger`] that fires it from a MIDI controller.
//!
//! Panels live in the project file under the `panels` field, absent from old files and from
//! projects without panels. They are only changed through [`crate::Command`]s (add, remove,
//! rename, update, move), so every change is undoable. This module is data only: drawing and
//! playing a panel is the job of the user interface.
//!
//! **Orphan targets.** Removing a node or a preset does not touch the panels: a widget whose
//! target no longer exists stays in place, reported as "target missing" by
//! [`Graph::widget_target_status`] (never an error, never a crash). Undoing the removal makes
//! the target valid again with no other step, and a project that is saved and reloaded keeps its
//! layout. The UI shows such a widget disabled; the user rebinds or deletes it.

use serde::{Deserialize, Serialize};

use crate::show::PresetId;
use crate::{Graph, GraphError, NodeId, registry};

/// Stable id of a panel (increasing, never reused while the project is open).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PanelId(pub u64);

/// Stable id of a widget (increasing, never reused while the project is open, unique across panels).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WidgetId(pub u64);

/// What a widget is and how it behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetKind {
    /// Vertical slider on a numeric parameter.
    Fader,
    /// Horizontal slider on a numeric parameter.
    FaderHorizontal,
    /// Rotary control on a numeric parameter.
    Knob,
    /// Momentary button: writes 1 (true) while it is held, 0 (false) when released.
    Button,
    /// Latching button: flips a boolean (or a 0/1 number) at each press.
    Toggle,
    /// Two-axis pad: drives a Vec2 parameter, or two numeric parameters (component 0 is x,
    /// component 1 is y of a Vec2 target).
    Xy,
    /// Recalls a preset, with the fade of the pad (target: a preset).
    PresetPad,
    /// Plays the next cue of the cue list (GO).
    CueGo,
    /// Plays the previous cue of the cue list.
    CueBack,
    /// Static text, no target.
    Label,
}

impl WidgetKind {
    fn takes_param(self) -> bool {
        matches!(self, Self::Fader | Self::FaderHorizontal | Self::Knob | Self::Button | Self::Toggle | Self::Xy)
    }
}

/// What a widget drives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WidgetTarget {
    /// A parameter of a node; `component` selects one component of a vector or color
    /// (0 to 3), absent: the whole value.
    Param {
        node: NodeId,
        param: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        component: Option<u8>,
    },
    /// A preset, for a [`WidgetKind::PresetPad`].
    Preset { preset: PresetId },
}

/// Whether the target of a widget still exists in the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetStatus {
    /// The widget has no target (unbound, or a label, or a cue button).
    None,
    /// The target exists.
    Present,
    /// The node, the parameter or the preset was removed: the widget is an orphan.
    Missing,
}

/// Kind of MIDI message a [`MidiTrigger`] listens to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MidiKind {
    /// Control change.
    Cc,
    /// Note on.
    Note,
}

/// A MIDI message that fires a widget (a pad or a GO).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiTrigger {
    /// Name of the input device (absent: any device).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// MIDI channel, 1 to 16.
    pub channel: u8,
    pub kind: MidiKind,
    /// Controller or note number, 0 to 127.
    pub number: u8,
}

/// One control of a panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Widget {
    pub id: WidgetId,
    pub kind: WidgetKind,
    /// Text shown on the widget.
    #[serde(default)]
    pub label: String,
    /// Top-left cell `[column, row]`, from 0.
    pub cell: [u32; 2],
    /// Size in cells `[width, height]`, at least 1 each.
    pub span: [u32; 2],
    /// RGBA color (not premultiplied); absent: the theme's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<WidgetTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi: Option<MidiTrigger>,
}

impl Widget {
    /// New widget (the id is assigned by the graph when it is added), one cell big.
    pub fn new(kind: WidgetKind, cell: [u32; 2]) -> Self {
        Self { id: WidgetId(0), kind, label: String::new(), cell, span: [1, 1], color: None, target: None, midi: None }
    }

    fn validate(&self, columns: u32) -> Result<(), GraphError> {
        if self.span.iter().any(|s| *s == 0) {
            return Err(GraphError::InvalidWidget(projekt_i18n::t!("error.graph.widget.span")));
        }
        if self.cell.iter().chain(&self.span).any(|c| *c > Panel::CELLS_MAX) || self.cell[0] + self.span[0] > columns {
            return Err(GraphError::InvalidWidget(projekt_i18n::t!("error.graph.widget.outside", columns = columns)));
        }
        match (&self.target, self.kind) {
            (None, _) => {}
            (Some(WidgetTarget::Param { component, .. }), k) if k.takes_param() => {
                if component.is_some_and(|c| c > 3) {
                    return Err(GraphError::InvalidWidget(projekt_i18n::t!("error.graph.widget.component")));
                }
            }
            (Some(WidgetTarget::Preset { .. }), WidgetKind::PresetPad) => {}
            _ => return Err(GraphError::InvalidWidget(projekt_i18n::t!("error.graph.widget.target_kind"))),
        }
        if let Some(m) = &self.midi
            && (!(1..=16).contains(&m.channel) || m.number > 127)
        {
            return Err(GraphError::InvalidWidget(projekt_i18n::t!("error.graph.widget.midi")));
        }
        Ok(())
    }
}

/// A page of widgets laid out on a grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Panel {
    pub id: PanelId,
    pub name: String,
    /// Number of grid columns, 1 to [`Panel::COLUMNS_MAX`].
    pub columns: u32,
    #[serde(default)]
    pub widgets: Vec<Widget>,
}

impl Panel {
    /// Most columns a panel can have.
    pub const COLUMNS_MAX: u32 = 32;
    /// Largest cell coordinate or span of a widget.
    pub const CELLS_MAX: u32 = 1024;

    /// New empty panel (the id is assigned by the graph when it is added).
    pub fn new(name: impl Into<String>, columns: u32) -> Self {
        Self { id: PanelId(0), name: name.into(), columns, widgets: Vec::new() }
    }

    pub fn widget(&self, id: WidgetId) -> Option<&Widget> {
        self.widgets.iter().find(|w| w.id == id)
    }

    fn validate(&self) -> Result<(), GraphError> {
        if self.name.trim().is_empty() {
            return Err(GraphError::EmptyName);
        }
        if !(1..=Self::COLUMNS_MAX).contains(&self.columns) {
            return Err(GraphError::InvalidWidget(projekt_i18n::t!("error.graph.widget.columns", max = Self::COLUMNS_MAX)));
        }
        for (i, w) in self.widgets.iter().enumerate() {
            w.validate(self.columns)?;
            if self.widgets[..i].iter().any(|o| o.id == w.id) {
                return Err(GraphError::WidgetExists(w.id));
            }
        }
        Ok(())
    }
}

impl Graph {
    /// The control panels of the project, in display order.
    pub fn panels(&self) -> &[Panel] {
        &self.panels
    }

    pub fn panel(&self, id: PanelId) -> Option<&Panel> {
        self.panels.iter().find(|p| p.id == id)
    }

    /// Id the next added panel will get.
    pub fn next_panel_id(&self) -> PanelId {
        PanelId(self.next_panel)
    }

    /// Id the next added widget will get.
    pub fn next_widget_id(&self) -> WidgetId {
        WidgetId(self.next_widget)
    }

    /// Whether the target of `widget` still exists: a removed node, parameter or preset makes the
    /// widget an orphan ([`TargetStatus::Missing`]), which is shown but never an error.
    pub fn widget_target_status(&self, widget: &Widget) -> TargetStatus {
        match &widget.target {
            None => TargetStatus::None,
            Some(WidgetTarget::Param { node, param, .. }) => {
                let found = self
                    .node(*node)
                    .is_some_and(|n| registry().get(&n.kind).is_some_and(|d| d.param(param).is_some()) || n.params.contains_key(param));
                if found { TargetStatus::Present } else { TargetStatus::Missing }
            }
            Some(WidgetTarget::Preset { preset }) => {
                if self.show.preset(*preset).is_some() { TargetStatus::Present } else { TargetStatus::Missing }
            }
        }
    }

    /// Checks the panels of a loaded graph and its counters.
    pub(crate) fn validate_panels(&self) -> Result<(), GraphError> {
        let (mut max_panel, mut max_widget) = (0, 0);
        for (i, p) in self.panels.iter().enumerate() {
            p.validate()?;
            if self.panels[..i].iter().any(|o| o.id == p.id) {
                return Err(GraphError::PanelExists(p.id));
            }
            max_panel = max_panel.max(p.id.0);
            for w in &p.widgets {
                if self.panels.iter().filter(|o| o.id != p.id).any(|o| o.widget(w.id).is_some()) {
                    return Err(GraphError::WidgetExists(w.id));
                }
                max_widget = max_widget.max(w.id.0);
            }
        }
        if self.next_panel <= max_panel {
            return Err(GraphError::InconsistentCounter { next: self.next_panel, max: max_panel });
        }
        if self.next_widget <= max_widget {
            return Err(GraphError::InconsistentCounter { next: self.next_widget, max: max_widget });
        }
        Ok(())
    }

    fn panel_index(&self, id: PanelId) -> Result<usize, GraphError> {
        self.panels.iter().position(|p| p.id == id).ok_or(GraphError::UnknownPanel(id))
    }

    fn widget_exists(&self, id: WidgetId) -> bool {
        self.panels.iter().any(|p| p.widget(id).is_some())
    }

    /// Executes a panel command; returns (forward, inverse).
    pub(crate) fn exec_panel(&mut self, cmd: crate::Command) -> Result<(crate::Command, crate::Command), GraphError> {
        use crate::Command as C;
        Ok(match cmd {
            C::AddPanel { mut panel } => {
                panel.id = PanelId(self.next_panel);
                let mut next = self.next_widget;
                for w in &mut panel.widgets {
                    w.id = WidgetId(next);
                    next += 1;
                }
                let index = self.panels.len();
                self.exec_panel(C::RestorePanel { panel, index })?
            }
            C::RestorePanel { panel, index } => {
                panel.validate()?;
                if self.panel(panel.id).is_some() {
                    return Err(GraphError::PanelExists(panel.id));
                }
                if let Some(w) = panel.widgets.iter().find(|w| self.widget_exists(w.id)) {
                    return Err(GraphError::WidgetExists(w.id));
                }
                self.next_panel = self.next_panel.max(panel.id.0 + 1);
                for w in &panel.widgets {
                    self.next_widget = self.next_widget.max(w.id.0 + 1);
                }
                let id = panel.id;
                let index = index.min(self.panels.len());
                self.panels.insert(index, panel.clone());
                (C::RestorePanel { panel, index }, C::RemovePanel { id })
            }
            C::RemovePanel { id } => {
                let index = self.panel_index(id)?;
                let panel = self.panels.remove(index);
                (C::RemovePanel { id }, C::RestorePanel { panel, index })
            }
            C::RenamePanel { id, name } => {
                if name.trim().is_empty() {
                    return Err(GraphError::EmptyName);
                }
                let index = self.panel_index(id)?;
                let previous = std::mem::replace(&mut self.panels[index].name, name.clone());
                (C::RenamePanel { id, name }, C::RenamePanel { id, name: previous })
            }
            C::AddWidget { panel, mut widget } => {
                widget.id = WidgetId(self.next_widget);
                let index = self.panels[self.panel_index(panel)?].widgets.len();
                self.exec_panel(C::RestoreWidget { panel, widget, index })?
            }
            C::RestoreWidget { panel, widget, index } => {
                let p = self.panel_index(panel)?;
                widget.validate(self.panels[p].columns)?;
                if self.widget_exists(widget.id) {
                    return Err(GraphError::WidgetExists(widget.id));
                }
                self.next_widget = self.next_widget.max(widget.id.0 + 1);
                let id = widget.id;
                let widgets = &mut self.panels[p].widgets;
                let index = index.min(widgets.len());
                widgets.insert(index, widget.clone());
                (C::RestoreWidget { panel, widget, index }, C::RemoveWidget { panel, id })
            }
            C::RemoveWidget { panel, id } => {
                let p = self.panel_index(panel)?;
                let index = self.panels[p].widgets.iter().position(|w| w.id == id).ok_or(GraphError::UnknownWidget(id))?;
                let widget = self.panels[p].widgets.remove(index);
                (C::RemoveWidget { panel, id }, C::RestoreWidget { panel, widget, index })
            }
            C::UpdateWidget { panel, widget } => {
                let p = self.panel_index(panel)?;
                widget.validate(self.panels[p].columns)?;
                let w = self.panels[p].widgets.iter_mut().find(|w| w.id == widget.id).ok_or(GraphError::UnknownWidget(widget.id))?;
                let previous = std::mem::replace(w, widget.clone());
                (C::UpdateWidget { panel, widget }, C::UpdateWidget { panel, widget: previous })
            }
            C::MoveWidget { panel, id, cell } => {
                let p = self.panel_index(panel)?;
                let w = self.panels[p].widgets.iter().find(|w| w.id == id).ok_or(GraphError::UnknownWidget(id))?;
                let mut moved = w.clone();
                moved.cell = cell;
                moved.validate(self.panels[p].columns)?;
                let previous = w.cell;
                let w = self.panels[p].widgets.iter_mut().find(|w| w.id == id).expect("widget exists");
                w.cell = cell;
                (C::MoveWidget { panel, id, cell }, C::MoveWidget { panel, id, cell: previous })
            }
            other => unreachable!("not a panel command: {other:?}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, History};

    fn fader(cell: [u32; 2]) -> Widget {
        Widget::new(WidgetKind::Fader, cell)
    }

    /// A graph with a panel of 4 columns, a counter node and a preset.
    fn scene() -> (History, NodeId, PanelId) {
        let mut h = History::new(Graph::new());
        let n = h.apply(Command::AddNode { kind: "channels.counter".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        h.apply(Command::CapturePreset { name: "A".into(), nodes: vec![n] }).unwrap();
        h.apply(Command::AddPanel { panel: Panel::new("Live", 4) }).unwrap();
        (h, n, PanelId(1))
    }

    fn param_widget(node: NodeId) -> Widget {
        let mut w = fader([0, 0]);
        w.label = "Speed".into();
        w.target = Some(WidgetTarget::Param { node, param: "modulo".into(), component: None });
        w.midi = Some(MidiTrigger { device: None, channel: 1, kind: MidiKind::Cc, number: 7 });
        w
    }

    #[test]
    fn every_command_is_undone_and_redone() {
        let (mut h, n, panel) = scene();
        let steps: Vec<Command> = vec![
            Command::AddPanel { panel: Panel::new("Second", 8) },
            Command::RenamePanel { id: panel, name: "Renamed".into() },
            Command::AddWidget { panel, widget: param_widget(n) },
        ];
        for s in steps {
            let before = h.graph().clone();
            h.apply(s).unwrap();
            let after = h.graph().clone();
            assert_ne!(before, after);
            h.undo().unwrap();
            assert_eq!(*h.graph(), before);
            h.redo().unwrap();
            assert_eq!(*h.graph(), after);
        }
        let w = WidgetId(1);
        let mut updated = param_widget(n);
        updated.id = w;
        updated.kind = WidgetKind::Knob;
        updated.span = [2, 2];
        updated.color = Some([1, 2, 3, 255]);
        let steps = vec![
            Command::UpdateWidget { panel, widget: updated },
            Command::MoveWidget { panel, id: w, cell: [2, 3] },
            Command::RemoveWidget { panel, id: w },
            Command::RemovePanel { id: PanelId(2) },
            Command::RemovePanel { id: panel },
        ];
        for s in steps {
            let before = h.graph().clone();
            h.apply(s).unwrap();
            let after = h.graph().clone();
            assert_ne!(before, after);
            h.undo().unwrap();
            assert_eq!(*h.graph(), before);
            h.redo().unwrap();
            assert_eq!(*h.graph(), after);
        }
    }

    #[test]
    fn json_round_trip_and_old_files() {
        let (mut h, n, panel) = scene();
        h.apply(Command::AddWidget { panel, widget: param_widget(n) }).unwrap();
        let mut pad = Widget::new(WidgetKind::PresetPad, [1, 0]);
        pad.target = Some(WidgetTarget::Preset { preset: PresetId(1) });
        pad.midi = Some(MidiTrigger { device: Some("Launchpad".into()), channel: 10, kind: MidiKind::Note, number: 36 });
        h.apply(Command::AddWidget { panel, widget: pad }).unwrap();
        h.apply(Command::AddWidget { panel, widget: Widget::new(WidgetKind::CueGo, [2, 0]) }).unwrap();
        let json = h.graph().to_json();
        let g2 = Graph::from_json(&json).unwrap();
        assert_eq!(g2, *h.graph());
        assert_eq!(g2.to_json(), json);
        assert_eq!(g2.panels()[0].widgets.len(), 3);

        // A project without panels has no panel field at all, and loads unchanged.
        let plain = Graph::new().to_json();
        assert!(!plain.contains("panels") && !plain.contains("next_panel") && !plain.contains("next_widget"));
        let g = Graph::from_json(&plain).unwrap();
        assert!(g.panels().is_empty());
        assert_eq!(g.to_json(), plain);
    }

    #[test]
    fn removed_node_or_preset_leaves_an_orphan_widget() {
        let (mut h, n, panel) = scene();
        h.apply(Command::AddWidget { panel, widget: param_widget(n) }).unwrap();
        let mut pad = Widget::new(WidgetKind::PresetPad, [1, 0]);
        pad.target = Some(WidgetTarget::Preset { preset: PresetId(1) });
        h.apply(Command::AddWidget { panel, widget: pad }).unwrap();
        let status = |h: &History| -> Vec<TargetStatus> {
            h.graph().panels()[0].widgets.iter().map(|w| h.graph().widget_target_status(w)).collect()
        };
        assert_eq!(status(&h), [TargetStatus::Present, TargetStatus::Present]);
        h.apply(Command::RemoveNode { node: n }).unwrap();
        h.apply(Command::RemovePreset { id: PresetId(1) }).unwrap();
        assert_eq!(h.graph().panels()[0].widgets.len(), 2);
        assert_eq!(status(&h), [TargetStatus::Missing, TargetStatus::Missing]);
        // Still saved and reloaded.
        let g2 = Graph::from_json(&h.graph().to_json()).unwrap();
        assert_eq!(g2.panels(), h.graph().panels());
        // Undoing the removals makes the targets valid again.
        h.undo().unwrap();
        h.undo().unwrap();
        assert_eq!(status(&h), [TargetStatus::Present, TargetStatus::Present]);
    }

    #[test]
    fn invalid_commands_are_refused_and_change_nothing() {
        let (mut h, n, panel) = scene();
        let before = h.graph().clone();
        let mut bad_span = fader([0, 0]);
        bad_span.span = [0, 1];
        let mut outside = fader([3, 0]);
        outside.span = [2, 1];
        let mut wrong_target = Widget::new(WidgetKind::PresetPad, [0, 0]);
        wrong_target.target = Some(WidgetTarget::Param { node: n, param: "modulo".into(), component: None });
        let mut bad_midi = fader([0, 0]);
        bad_midi.midi = Some(MidiTrigger { device: None, channel: 0, kind: MidiKind::Cc, number: 1 });
        for w in [bad_span, outside, wrong_target, bad_midi] {
            assert!(matches!(h.apply(Command::AddWidget { panel, widget: w }), Err(GraphError::InvalidWidget(_))));
        }
        assert_eq!(h.apply(Command::AddWidget { panel: PanelId(9), widget: fader([0, 0]) }).unwrap_err(), GraphError::UnknownPanel(PanelId(9)));
        assert_eq!(h.apply(Command::RemoveWidget { panel, id: WidgetId(9) }).unwrap_err(), GraphError::UnknownWidget(WidgetId(9)));
        assert_eq!(h.apply(Command::RenamePanel { id: panel, name: " ".into() }).unwrap_err(), GraphError::EmptyName);
        assert!(h.apply(Command::AddPanel { panel: Panel::new("x", 0) }).is_err());
        assert_eq!(*h.graph(), before);
    }

    #[test]
    fn batch_is_atomic_and_ids_are_not_reused() {
        let (mut h, _n, panel) = scene();
        let bad = Command::Batch(vec![Command::AddWidget { panel, widget: fader([0, 0]) }, Command::RemoveWidget { panel, id: WidgetId(99) }]);
        let before = h.graph().clone();
        assert!(h.apply(bad).is_err());
        assert_eq!(*h.graph(), before);
        h.apply(Command::AddWidget { panel, widget: fader([0, 0]) }).unwrap();
        h.apply(Command::RemoveWidget { panel, id: WidgetId(1) }).unwrap();
        let a = h.apply(Command::AddWidget { panel, widget: fader([1, 0]) }).unwrap();
        assert!(matches!(&a.forward, Command::RestoreWidget { widget, .. } if widget.id == WidgetId(2)));
    }
}
