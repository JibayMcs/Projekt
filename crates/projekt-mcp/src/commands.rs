//! Commands of the `apply_commands` batch: simple JSON on the MCP side, translated into the
//! model's [`Command`], validated dry-run on a copy of the history, then applied as a block.

use std::collections::BTreeMap;

use projekt_graph::{Binding, Command, History, NodeId, Origin, PanelId, ParamKind, ParamValue, Preset, PresetId, registry};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Reference to a node: an existing id, or the `ref` of an `add_node` of the same batch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum McpNode {
    /// Id of an existing node.
    Id(u64),
    /// Name given by `ref` to a node created earlier in the same batch.
    Ref(String),
}

/// Port of a node.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct McpPort {
    /// Node that owns the port: an id, or the `ref` of a node created earlier in the batch.
    pub node: McpNode,
    /// Name of the port (see `describe_capabilities`).
    pub port: String,
}

/// One command of the batch (field `op`: name of the operation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum McpCommand {
    /// Adds a node. `params` sets parameters (JSON values: number, boolean, text, array of
    /// 2 / 3 / 4 numbers for vec2 / vec3 / color).
    AddNode {
        /// Node type id (see `describe_capabilities`), for example `texture.color`.
        kind: String,
        /// Position in the editor, `[x, y]` (default `[0, 0]`).
        #[serde(default)]
        position: [f32; 2],
        /// Display name of the node (absent: default name).
        name: Option<String>,
        /// Local name to designate this node in the following commands of the batch.
        #[serde(rename = "ref")]
        ref_: Option<String>,
        /// Parameters to set, as `{param_id: value}`.
        #[serde(default)]
        params: BTreeMap<String, Value>,
    },
    /// Removes a node and its links.
    RemoveNode { node: McpNode },
    /// Connects an output (`from`) to an input (`to`).
    Connect { from: McpPort, to: McpPort },
    /// Removes the link between an output (`from`) and an input (`to`).
    Disconnect { from: McpPort, to: McpPort },
    /// Sets a parameter of a node. `value`: number, boolean, text, or array of 2 / 3 / 4 numbers.
    SetParam { node: McpNode, param: String, value: Value },
    /// Binds a numeric parameter to a channel of a Channels node: `channel * scale + offset`,
    /// optionally clamped to `range` (`[min, max]`). `scale` defaults to 1, `offset` to 0.
    BindModulation {
        node: McpNode,
        param: String,
        /// Channels node that provides the channel.
        source: McpNode,
        channel: String,
        scale: Option<f32>,
        offset: Option<f32>,
        range: Option<[f32; 2]>,
    },
    /// Removes the modulation binding of a parameter.
    UnbindModulation { node: McpNode, param: String },
    /// Computes a parameter with a Rhai expression, in place of its modulation or of its former
    /// expression: `sin(time) * 0.5 + ch("LFO", "value")`. `param`: a parameter id, or one component
    /// (`color.r`, `offset.x`).
    SetExpression {
        node: McpNode,
        param: String,
        /// Reads `time`, `dt`, `tempo`, `beats`, `beat`, `bar`, `playing`, `value` (the entered
        /// value) and `ch("node name", "channel")` for a Channels node of the same level; write
        /// `"name#id"` when several nodes have this name. `cell("table name", row, "column")` gives
        /// the text of a cell of a `channels.table` node.
        expression: String,
    },
    /// Removes the expression of a parameter, which takes its entered value back.
    RemoveExpression { node: McpNode, param: String },
    /// Moves a node to a position `[x, y]` in the editor.
    MoveNode { node: McpNode, position: [f32; 2] },
    /// Sets the body size of a node, `[width, height]` in graph units (between the minimum and
    /// the maximum of the model); `size` absent or null: the automatic size.
    ResizeNode { node: McpNode, size: Option<[f32; 2]> },
    /// Renames a node.
    RenameNode { node: McpNode, name: String },
    /// Arranges the nodes of a component from left to right (`component` absent: the root),
    /// or only those of `nodes`. A single batch of moves.
    ArrangeNodes { component: Option<McpNode>, nodes: Option<Vec<McpNode>> },
    /// Groups nodes of the same level into a new component. `ref` designates it for the
    /// following commands of the batch; its id is returned in `created_ids`.
    Group {
        nodes: Vec<McpNode>,
        name: Option<String>,
        #[serde(rename = "ref")]
        ref_: Option<String>,
    },
    /// Ungroups a component: its content goes back to its level.
    Ungroup { component: McpNode },
    /// Exposes the parameter `param` of the node `node` (contained in `component`) under the name `name`.
    ExposeParam { component: McpNode, node: McpNode, param: String, name: Option<String> },
    /// Removes an exposed parameter from the component (the inner parameter does not change).
    HideParam { component: McpNode, name: String },
    /// Captures the current parameter values of `nodes` (a component brings its whole content)
    /// as a new preset named `name`.
    CapturePreset { name: String, nodes: Vec<McpNode> },
    /// Captures the current values again into an existing preset (same nodes), keeping its name.
    UpdatePreset { preset: u64 },
    /// Renames a preset.
    RenamePreset { preset: u64, name: String },
    /// Removes a preset and the cues that recall it.
    RemovePreset { preset: u64 },
    /// Moves a preset to position `index` of the list (from 0).
    MovePreset { preset: u64, index: usize },
    /// Replaces the whole cue list, in playing order.
    SetCues { cues: Vec<crate::presets::McpCue> },
    /// Adds a control panel (a grid of `columns` columns) at the end of the list.
    AddPanel { name: String, columns: u32 },
    /// Removes a control panel with its widgets.
    RemovePanel { panel: u64 },
    /// Renames a control panel.
    RenamePanel { panel: u64, name: String },
    /// Adds a widget at the end of a panel.
    AddWidget { panel: u64, widget: crate::panels::McpWidget },
    /// Replaces a whole widget of a panel.
    UpdateWidget { panel: u64, id: u64, widget: crate::panels::McpWidget },
    /// Removes a widget from a panel.
    RemoveWidget { panel: u64, id: u64 },
    /// Moves a widget to another top-left cell `[column, row]` of its panel.
    MoveWidget { panel: u64, id: u64, cell: [u32; 2] },
}

/// Node created by a batch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreatedId {
    #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
    pub ref_: Option<String>,
    pub id: u64,
}

/// Result of an applied batch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BatchResult {
    pub created_ids: Vec<CreatedId>,
    /// Revision of the graph after the batch.
    pub revision: u64,
}

/// Validation error of a command of the batch (nothing is applied).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandError {
    /// Position of the command in the batch (starting at 0).
    pub index: usize,
    pub message: String,
}

fn err(index: usize, message: impl Into<String>) -> CommandError {
    CommandError { index, message: message.into() }
}

fn resolve(n: &McpNode, refs: &BTreeMap<String, NodeId>) -> Result<NodeId, String> {
    match n {
        McpNode::Id(i) => Ok(NodeId(*i)),
        McpNode::Ref(r) => refs
            .get(r.trim_start_matches('$'))
            .copied()
            .or_else(|| r.parse::<u64>().ok().map(NodeId))
            .ok_or_else(|| format!("unknown reference: {r}")),
    }
}

fn numbers<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let a = v.as_array()?;
    if a.len() != N {
        return None;
    }
    let mut out = [0.0; N];
    for (o, x) in out.iter_mut().zip(a) {
        *o = x.as_f64()? as f32;
    }
    Some(out)
}

/// Converts a JSON value into a parameter value, according to the expected kind (deduced from
/// the JSON when the parameter is not known to the registry).
fn param_value(v: &Value, kind: Option<ParamKind>) -> Result<ParamValue, String> {
    let kind = kind.or(match v {
        Value::Bool(_) => Some(ParamKind::Bool),
        Value::Number(_) => Some(ParamKind::Float),
        Value::String(_) => Some(ParamKind::Text),
        Value::Array(a) => match a.len() {
            2 => Some(ParamKind::Vec2),
            3 => Some(ParamKind::Vec3),
            4 => Some(ParamKind::Color),
            _ => None,
        },
        _ => None,
    });
    let wrong = || format!("unexpected JSON value for a {kind:?} parameter: {v}");
    match kind.ok_or_else(wrong)? {
        ParamKind::Float => v.as_f64().map(|x| ParamValue::Float(x as f32)).ok_or_else(wrong),
        ParamKind::Int => v
            .as_i64()
            .or_else(|| v.as_f64().filter(|x| x.fract() == 0.0).map(|x| x as i64))
            .and_then(|x| i32::try_from(x).ok())
            .map(ParamValue::Int)
            .ok_or_else(wrong),
        ParamKind::Bool => v.as_bool().map(ParamValue::Bool).ok_or_else(wrong),
        ParamKind::Vec2 => numbers::<2>(v).map(ParamValue::Vec2).ok_or_else(wrong),
        ParamKind::Vec3 => numbers::<3>(v).map(ParamValue::Vec3).ok_or_else(wrong),
        ParamKind::Color => numbers::<4>(v).map(ParamValue::Color).ok_or_else(wrong),
        ParamKind::Text => v.as_str().map(|s| ParamValue::Text(s.to_string())).ok_or_else(wrong),
        ParamKind::Points => v
            .as_array()
            .and_then(|a| a.iter().map(numbers::<2>).collect::<Option<Vec<_>>>())
            .map(ParamValue::Points)
            .ok_or_else(|| format!("expected a list of [x, y] pairs for a Points parameter: {v}")),
    }
}

/// Value of a parameter as simple JSON: number, boolean, text, or array of numbers for
/// vectors and colors (the same format that `param_value` reads).
pub fn value_json(v: &ParamValue) -> Value {
    match v {
        ParamValue::Float(x) => serde_json::json!(x),
        ParamValue::Int(x) => serde_json::json!(x),
        ParamValue::Bool(b) => Value::Bool(*b),
        ParamValue::Vec2(a) => serde_json::json!(a),
        ParamValue::Vec3(a) => serde_json::json!(a),
        ParamValue::Color(a) => serde_json::json!(a),
        ParamValue::Text(t) => Value::String(t.clone()),
        ParamValue::Points(p) => serde_json::json!(p),
    }
}

fn existing_preset(h: &History, id: u64) -> Result<Preset, String> {
    h.graph().show().preset(PresetId(id)).cloned().ok_or_else(|| format!("unknown preset: {id} (see list_presets)"))
}

fn param_kind(h: &History, node: NodeId, param: &str) -> Option<ParamKind> {
    let kind = &h.graph().node(node)?.kind;
    registry().get(kind)?.param(param).map(|p| p.type_)
}

/// Validates the batch on a copy of the history (all the errors are reported), then applies it
/// as a block: a single history entry, undone by one `undo`. On error, the real history is
/// not touched.
pub fn apply_commands(h: &mut History, commands: Vec<McpCommand>) -> Result<BatchResult, Vec<CommandError>> {
    let mut trial = h.clone();
    let mut refs: BTreeMap<String, NodeId> = BTreeMap::new();
    let mut created_ids = Vec::new();
    let mut batch: Vec<Command> = Vec::new();
    let mut errors = Vec::new();

    for (i, c) in commands.iter().enumerate() {
        let translated = translate(c, &trial, &refs);
        let cmds = match translated {
            Ok(cmds) => cmds,
            Err(m) => {
                errors.push(err(i, m));
                continue;
            }
        };
        // Only a node addition and a grouping create a node designated by the command:
        // `created` only comes from their primitive (AddNode or Group), never from the settings.
        let designated = match c {
            McpCommand::AddNode { ref_, .. } | McpCommand::Group { ref_, .. } => Some(ref_),
            _ => None,
        };
        for cmd in cmds {
            match trial.apply(cmd.clone()) {
                Ok(a) => {
                    batch.push(cmd);
                    if let (Some(id), Some(ref_)) = (a.created, designated) {
                        if let Some(r) = ref_ {
                            refs.insert(r.trim_start_matches('$').to_string(), id);
                        }
                        created_ids.push(CreatedId { ref_: ref_.clone(), id: id.0 });
                    }
                }
                Err(e) => {
                    errors.push(err(i, e.to_string()));
                    break;
                }
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    if !batch.is_empty() {
        // An MCP batch always has the MCP origin, whether the host wraps it in
        // `with_origin` or not: this is what lets `undo` (MCP) refuse a gesture of the user.
        h.with_origin(Origin::Mcp, |h| h.apply_batch(batch)).map_err(|e| vec![err(0, e.to_string())])?;
    }
    Ok(BatchResult { created_ids, revision: h.graph().revision() })
}

fn translate(c: &McpCommand, h: &History, refs: &BTreeMap<String, NodeId>) -> Result<Vec<Command>, String> {
    let n = |x: &McpNode| resolve(x, refs);
    let port = |p: &McpPort| Ok::<_, String>((resolve(&p.node, refs)?, p.port.clone()));
    Ok(match c {
        McpCommand::AddNode { kind, position, name, params, .. } => {
            let def = registry().get(kind).ok_or_else(|| format!("unknown node type: {kind}"))?;
            let mut cmds = vec![Command::AddNode { kind: kind.clone(), position: *position, name: name.clone() }];
            let future = h.graph().next_node_id();
            for (p, v) in params {
                let param_kind = def.param(p).map(|d| d.type_);
                cmds.push(Command::SetParam { node: future, param: p.clone(), value: param_value(v, param_kind)? });
            }
            cmds
        }
        McpCommand::RemoveNode { node } => vec![Command::RemoveNode { node: n(node)? }],
        McpCommand::Connect { from, to } => vec![Command::Connect { from: port(from)?, to: port(to)? }],
        McpCommand::Disconnect { from, to } => vec![Command::Disconnect { from: port(from)?, to: port(to)? }],
        McpCommand::SetParam { node, param, value: v } => {
            let node = n(node)?;
            let value = param_value(v, param_kind(h, node, param))?;
            vec![Command::SetParam { node, param: param.clone(), value }]
        }
        McpCommand::BindModulation { node, param, source, channel, scale, offset, range } => {
            let mut binding = Binding::new(n(source)?, channel);
            binding.scale = scale.unwrap_or(1.0);
            binding.offset = offset.unwrap_or(0.0);
            binding.range = *range;
            vec![Command::BindParam { node: n(node)?, param: param.clone(), binding }]
        }
        McpCommand::UnbindModulation { node, param } => {
            vec![Command::UnbindParam { node: n(node)?, param: param.clone() }]
        }
        McpCommand::SetExpression { node, param, expression } => {
            let node = n(node)?;
            let expression = h.graph().parse_expression(node, param, expression).map_err(|e| e.to_string())?;
            vec![Command::SetExpression { node, param: param.clone(), expression }]
        }
        McpCommand::RemoveExpression { node, param } => {
            vec![Command::RemoveExpression { node: n(node)?, param: param.clone() }]
        }
        McpCommand::MoveNode { node, position } => vec![Command::MoveNode { node: n(node)?, position: *position }],
        McpCommand::ResizeNode { node, size } => vec![Command::ResizeNode { node: n(node)?, size: *size }],
        McpCommand::RenameNode { node, name } => vec![Command::RenameNode { node: n(node)?, name: name.clone() }],
        McpCommand::Group { nodes, name, .. } => {
            let nodes = nodes.iter().map(n).collect::<Result<Vec<NodeId>, String>>()?;
            vec![Command::Group { nodes, name: name.clone() }]
        }
        McpCommand::Ungroup { component } => vec![Command::Ungroup { component: n(component)? }],
        McpCommand::ExposeParam { component, node, param, name } => vec![Command::ExposeParam {
            component: n(component)?,
            node: n(node)?,
            param: param.clone(),
            name: name.clone(),
        }],
        McpCommand::HideParam { component, name } => {
            vec![Command::HideParam { component: n(component)?, name: name.clone() }]
        }
        McpCommand::CapturePreset { name, nodes } => {
            let nodes = nodes.iter().map(n).collect::<Result<Vec<NodeId>, String>>()?;
            vec![Command::CapturePreset { name: name.clone(), nodes }]
        }
        McpCommand::UpdatePreset { preset } => {
            let mut p = existing_preset(h, *preset)?;
            let nodes: Vec<NodeId> = p.component.map_or_else(|| p.values.keys().copied().collect(), |c| vec![c]);
            p.values = h.graph().capture_values(&nodes);
            vec![Command::UpdatePreset { preset: p }]
        }
        McpCommand::RenamePreset { preset, name } => {
            let mut p = existing_preset(h, *preset)?;
            p.name = name.clone();
            vec![Command::UpdatePreset { preset: p }]
        }
        McpCommand::RemovePreset { preset } => vec![Command::RemovePreset { id: PresetId(*preset) }],
        McpCommand::MovePreset { preset, index } => vec![Command::MovePreset { id: PresetId(*preset), index: *index }],
        McpCommand::SetCues { cues } => {
            vec![Command::SetCues { cues: cues.iter().map(|c| c.to_cue()).collect::<Result<_, _>>()? }]
        }
        McpCommand::AddPanel { name, columns } => {
            vec![Command::AddPanel { panel: projekt_graph::Panel::new(name.clone(), *columns) }]
        }
        McpCommand::RemovePanel { panel } => vec![Command::RemovePanel { id: PanelId(*panel) }],
        McpCommand::RenamePanel { panel, name } => vec![Command::RenamePanel { id: PanelId(*panel), name: name.clone() }],
        McpCommand::AddWidget { panel, widget } => {
            vec![Command::AddWidget { panel: PanelId(*panel), widget: widget.to_widget()? }]
        }
        McpCommand::UpdateWidget { panel, id, widget } => {
            let mut widget = widget.to_widget()?;
            widget.id = crate::panels::widget_id(*id);
            vec![Command::UpdateWidget { panel: PanelId(*panel), widget }]
        }
        McpCommand::RemoveWidget { panel, id } => {
            vec![Command::RemoveWidget { panel: PanelId(*panel), id: crate::panels::widget_id(*id) }]
        }
        McpCommand::MoveWidget { panel, id, cell } => {
            vec![Command::MoveWidget { panel: PanelId(*panel), id: crate::panels::widget_id(*id), cell: *cell }]
        }
        McpCommand::ArrangeNodes { component, nodes } => {
            let level = component.as_ref().map(n).transpose()?;
            if let Some(c) = level
                && !h.graph().is_component(c)
            {
                return Err(format!("node {} is not a component", c.0));
            }
            let chosen = nodes.as_ref().map(|v| v.iter().map(n).collect::<Result<Vec<NodeId>, String>>()).transpose()?;
            match projekt_graph::arrange::arrange(h.graph(), level, chosen.as_deref()) {
                Command::Batch(v) => v,
                other => vec![other],
            }
        }
    })
}

#[cfg(test)]
mod points_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn points_are_read_and_written_as_pairs() {
        let v = param_value(&json!([[0.0, 0.5], [1, 0.25]]), Some(ParamKind::Points)).unwrap();
        assert_eq!(v, ParamValue::Points(vec![[0.0, 0.5], [1.0, 0.25]]));
        assert_eq!(value_json(&v), json!([[0.0, 0.5], [1.0, 0.25]]));
        assert_eq!(param_value(&json!([]), Some(ParamKind::Points)).unwrap(), ParamValue::Points(vec![]));
    }

    #[test]
    fn malformed_points_are_refused() {
        for bad in [json!([[0.0]]), json!([[0.0, 1.0, 2.0]]), json!([0.0, 1.0]), json!("x"), json!([["a", 1]])] {
            assert!(param_value(&bad, Some(ParamKind::Points)).is_err(), "{bad}");
        }
    }
}
