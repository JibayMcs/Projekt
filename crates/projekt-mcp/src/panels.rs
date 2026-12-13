//! Control panels seen from the MCP: JSON of the list, and the widget description of the tool.

use projekt_graph::{
    Graph, MidiKind, MidiTrigger, NodeId, Panel, PresetId, TargetStatus, Widget, WidgetId, WidgetKind, WidgetTarget,
};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// What a widget drives: a parameter (`node` and `param`, and `component` for one component of
/// a vector or color) or a preset (`preset`), never both.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct McpTarget {
    /// Id of the node whose parameter is driven.
    pub node: Option<u64>,
    /// Id of the parameter (see `describe_node`).
    pub param: Option<String>,
    /// Component of a Vec2, Vec3 or Color parameter, 0 to 3 (absent: the whole value).
    pub component: Option<u8>,
    /// Id of the recalled preset (for a `preset_pad`, see `list_presets`).
    pub preset: Option<u64>,
}

/// MIDI message that fires a widget (a pad or a GO).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct McpMidi {
    /// Name of the input device (absent: any device).
    pub device: Option<String>,
    /// MIDI channel, 1 to 16.
    pub channel: u8,
    /// `cc` (control change) or `note`.
    pub kind: String,
    /// Controller or note number, 0 to 127.
    pub number: u8,
}

/// A widget of a panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct McpWidget {
    /// `fader` (vertical), `fader_horizontal`, `knob`, `button` (momentary: 1 while held),
    /// `toggle`, `xy`, `preset_pad` (recalls a preset), `cue_go`, `cue_back` or `label`.
    pub kind: String,
    /// Text shown on the widget.
    #[serde(default)]
    pub label: String,
    /// Top-left cell `[column, row]`, from 0.
    pub cell: [u32; 2],
    /// Size in cells `[width, height]` (default `[1, 1]`). The widget must fit in the columns of the panel.
    pub span: Option<[u32; 2]>,
    /// RGBA color `[r, g, b, a]`, 0 to 255 (absent: theme color).
    pub color: Option<[u8; 4]>,
    /// What it drives: a parameter for faders, knobs, buttons, toggles and XY pads, a preset for a
    /// `preset_pad`; none for `cue_go`, `cue_back` and `label`. May be absent (unbound widget).
    pub target: Option<McpTarget>,
    /// MIDI message that fires it.
    pub midi: Option<McpMidi>,
}

impl McpWidget {
    /// The model's widget (the id is assigned by the graph when it is added).
    pub(crate) fn to_widget(&self) -> Result<Widget, String> {
        let kind: WidgetKind = serde_json::from_value(Value::String(self.kind.clone())).map_err(|_| {
            format!(
                "unknown widget kind \"{}\": fader, fader_horizontal, knob, button, toggle, xy, preset_pad, cue_go, cue_back or label",
                self.kind
            )
        })?;
        let target = match &self.target {
            None => None,
            Some(McpTarget { node: Some(n), param: Some(p), component, preset: None }) => {
                Some(WidgetTarget::Param { node: NodeId(*n), param: p.clone(), component: *component })
            }
            Some(McpTarget { node: None, param: None, component: None, preset: Some(p) }) => {
                Some(WidgetTarget::Preset { preset: PresetId(*p) })
            }
            Some(_) => return Err("a target is either {node, param, component?} or {preset}".into()),
        };
        let midi = match &self.midi {
            None => None,
            Some(m) => {
                let kind = match m.kind.as_str() {
                    "cc" => MidiKind::Cc,
                    "note" => MidiKind::Note,
                    other => return Err(format!("unknown MIDI kind \"{other}\": cc or note")),
                };
                Some(MidiTrigger { device: m.device.clone(), channel: m.channel, kind, number: m.number })
            }
        };
        let mut w = Widget::new(kind, self.cell);
        w.label = self.label.clone();
        w.span = self.span.unwrap_or([1, 1]);
        w.color = self.color;
        w.target = target;
        w.midi = midi;
        Ok(w)
    }
}

fn widget_json(graph: &Graph, w: &Widget) -> Value {
    let status = match graph.widget_target_status(w) {
        TargetStatus::None => "none",
        TargetStatus::Present => "present",
        TargetStatus::Missing => "missing",
    };
    let mut v = serde_json::to_value(w).unwrap_or(Value::Null);
    v["target_status"] = json!(status);
    v
}

/// Panels of a graph with their widgets. `target_status` says whether the target still exists
/// (`present`), was removed (`missing`: an orphan widget, kept in place) or is not set (`none`).
pub fn panels_json(graph: &Graph) -> Value {
    let panels: Vec<Value> = graph
        .panels()
        .iter()
        .map(|p: &Panel| {
            json!({
                "id": p.id.0,
                "name": p.name,
                "columns": p.columns,
                "widgets": p.widgets.iter().map(|w| widget_json(graph, w)).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({ "panels": panels })
}

/// Id of a widget as the model has it.
pub(crate) fn widget_id(id: u64) -> WidgetId {
    WidgetId(id)
}
