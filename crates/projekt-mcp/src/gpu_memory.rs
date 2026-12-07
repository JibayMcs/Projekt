//! JSON of the GPU memory estimate in the `get_performance` report.
//!
//! The engine computes the estimate (`projekt_engine::Engine::gpu_memory`), the application
//! gives the names of the nodes: this module only shapes the output, so that the tool and the
//! Performance panel agree on it.

use projekt_graph::NodeId;
use serde_json::{Value, json};

/// Number of nodes listed in `top_nodes`.
pub const TOP_NODES: usize = 10;

/// A node holding GPU memory: its name and type (kind) are the ones of the graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryEntry {
    pub node: NodeId,
    pub name: String,
    pub kind: String,
    /// Estimated bytes.
    pub bytes: u64,
}

/// Bytes in mebibytes (MB of the report), rounded to the thousandth.
pub fn mb(bytes: u64) -> f64 {
    (bytes as f64 / 1_048_576.0 * 1000.0).round() / 1000.0
}

/// `gpu_memory` of `get_performance`: `total_mb` (nodes and pool), `pool_mb` (free textures of
/// the pool, owned by no node) and `top_nodes`, the [`TOP_NODES`] largest entries. `entries`
/// must be sorted from the largest to the smallest.
pub fn gpu_memory_json(total: u64, pool: u64, entries: &[MemoryEntry]) -> Value {
    let top: Vec<Value> = entries
        .iter()
        .take(TOP_NODES)
        .map(|e| json!({ "node": e.node.0, "type": e.kind, "name": e.name, "mb": mb(e.bytes) }))
        .collect();
    json!({ "total_mb": mb(total), "pool_mb": mb(pool), "top_nodes": top })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_lists_the_largest_nodes_in_mebibytes() {
        let entries: Vec<MemoryEntry> = (0..12)
            .map(|i| MemoryEntry { node: NodeId(i), name: format!("n{i}"), kind: "texture.color".into(), bytes: 1_048_576 * (12 - i) })
            .collect();
        let total: u64 = entries.iter().map(|e| e.bytes).sum();
        let v = gpu_memory_json(total, 2_097_152, &entries);
        assert_eq!(v["total_mb"], mb(total));
        assert_eq!(v["pool_mb"], 2.0);
        let top = v["top_nodes"].as_array().unwrap();
        assert_eq!(top.len(), TOP_NODES);
        assert_eq!(top[0], json!({ "node": 0, "type": "texture.color", "name": "n0", "mb": 12.0 }));
    }
}
