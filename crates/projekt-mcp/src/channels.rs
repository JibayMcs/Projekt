//! Reading the channels of Channels nodes (audio.analysis, value.lfo...) to tune thresholds.

use projekt_graph::{Graph, NodeId, PortType, registry};
use serde::{Deserialize, Serialize};

/// A named channel and its current value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelValue {
    pub name: String,
    pub value: f32,
}

/// A Channels node and its current channels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeChannels {
    pub id: u64,
    pub name: String,
    pub kind: String,
    pub channels: Vec<ChannelValue>,
}

/// True if the node type produces a Channels output.
pub fn produces_channels(kind: &str) -> bool {
    registry().get(kind).is_some_and(|d| d.outputs.iter().any(|p| p.type_ == PortType::Channels))
}

/// Channels of the requested nodes (or of all the Channels nodes of the graph), read by `values`.
/// An id missing from the graph, or of a node that produces no channels, is an error.
pub fn channels_report(
    graph: &Graph,
    nodes: Option<&[NodeId]>,
    values: impl Fn(NodeId) -> Vec<(String, f32)>,
) -> Result<Vec<NodeChannels>, String> {
    let targets: Vec<NodeId> = match nodes {
        Some(ids) => {
            for &id in ids {
                let Some(n) = graph.node(id) else { return Err(format!("node {} not found", id.0)) };
                if !produces_channels(&n.kind) {
                    return Err(format!("node {} ({}) produces no channels", id.0, n.kind));
                }
            }
            ids.to_vec()
        }
        None => graph.nodes().filter(|n| produces_channels(&n.kind)).map(|n| n.id).collect(),
    };
    Ok(targets
        .into_iter()
        .filter_map(|id| graph.node(id).map(|n| (id, n)))
        .map(|(id, n)| NodeChannels {
            id: id.0,
            name: n.name.clone(),
            kind: n.kind.clone(),
            channels: values(id).into_iter().map(|(name, value)| ChannelValue { name, value }).collect(),
        })
        .collect())
}
