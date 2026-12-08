//! Presets and cues seen from the MCP: JSON of the list, and the request to play one.

use projekt_graph::{FadeCurve, Graph, PresetId};
use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// One cue of `set_cues`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct McpCue {
    /// Id of the recalled preset (see `list_presets`).
    pub preset: u64,
    /// Fade duration in seconds (0: cut). Default 0.
    #[serde(default)]
    pub fade: f32,
    /// Fade curve: `linear` (default), `smooth`, `ease_in` or `ease_out`.
    pub curve: Option<String>,
    /// Optional label of the cue.
    #[serde(default)]
    pub label: String,
}

impl McpCue {
    pub(crate) fn to_cue(&self) -> Result<projekt_graph::Cue, String> {
        let curve = curve_of(self.curve.as_deref())?;
        let mut c = projekt_graph::Cue::new(PresetId(self.preset), self.fade, curve);
        c.label = self.label.clone();
        Ok(c)
    }
}

/// Curve named `name` (absent: linear).
pub fn curve_of(name: Option<&str>) -> Result<FadeCurve, String> {
    match name {
        None => Ok(FadeCurve::Linear),
        Some(n) => FadeCurve::from_name(n).ok_or_else(|| format!("unknown fade curve \"{n}\": linear, smooth, ease_in or ease_out")),
    }
}

/// What to play (tool `recall_preset`).
#[derive(Debug, Clone, PartialEq)]
pub enum CueRequest {
    /// GO: the cue after the current one.
    Next,
    /// The cue before the current one.
    Previous,
    /// The cue at this position of the list (from 0).
    Go(usize),
    /// A preset outside the cue list, with this fade (seconds) and curve.
    Recall { preset: PresetId, fade: f32, curve: FadeCurve },
}

/// Presets (id, name, component, captured nodes and value count) and the cue list of a graph.
pub fn presets_json(graph: &Graph) -> Value {
    let show = graph.show();
    let presets: Vec<Value> = show
        .presets()
        .iter()
        .map(|p| {
            json!({
                "id": p.id.0,
                "name": p.name,
                "component": p.component.map(|c| c.0),
                "nodes": p.values.keys().map(|n| n.0).collect::<Vec<_>>(),
                "values": p.value_count(),
            })
        })
        .collect();
    let cues: Vec<Value> = show
        .cues()
        .iter()
        .enumerate()
        .map(|(i, c)| {
            json!({
                "index": i,
                "preset": c.preset.0,
                "preset_name": show.preset(c.preset).map(|p| p.name.as_str()),
                "fade": c.fade,
                "curve": c.curve.name(),
                "label": c.label,
            })
        })
        .collect();
    json!({ "presets": presets, "cues": cues })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{McpCommand, McpNode, apply_commands};
    use projekt_graph::{Command, History, NodeId};

    #[test]
    fn presets_and_cues_through_apply_commands() {
        let mut h = History::new(Graph::new());
        let n = h.apply(Command::AddNode { kind: "texture.color".into(), position: [0.0, 0.0], name: None }).unwrap().created.unwrap();
        let capture = McpCommand::CapturePreset { name: "A".into(), nodes: vec![McpNode::Id(n.0)] };
        let cues = McpCommand::SetCues { cues: vec![McpCue { preset: 1, fade: 2.0, curve: Some("smooth".into()), label: String::new() }] };
        apply_commands(&mut h, vec![capture, cues]).unwrap();
        apply_commands(&mut h, vec![McpCommand::RenamePreset { preset: 1, name: "B".into() }]).unwrap();
        let j = presets_json(h.graph());
        assert_eq!(j["presets"][0]["name"], "B");
        assert_eq!(j["presets"][0]["nodes"], json!([n.0]));
        assert_eq!(j["cues"][0]["curve"], "smooth");
        assert_eq!(j["cues"][0]["preset_name"], "B");
        // Errors: unknown preset, unknown curve; nothing applied.
        assert!(apply_commands(&mut h, vec![McpCommand::RemovePreset { preset: 9 }]).is_err());
        let bad = McpCommand::SetCues { cues: vec![McpCue { preset: 1, fade: 1.0, curve: Some("bounce".into()), label: String::new() }] };
        assert!(apply_commands(&mut h, vec![bad]).is_err());
        // The rename is undone in one step, then the capture and its cue.
        h.undo().unwrap();
        assert_eq!(h.graph().show().presets()[0].name, "A");
        h.undo().unwrap();
        assert!(h.graph().show().is_empty());
        assert!(h.graph().node(NodeId(n.0)).is_some());
    }
}
