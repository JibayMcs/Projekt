//! Replicator index: inside a template component, publishes the `index` of the copy (0 to
//! N-1), the `count` of copies and `fraction` (index / (count - 1), 0 for a single copy), to
//! modulate parameters. The replicator sets `index` and `count` on each copy; outside a
//! replicator, the node keeps its own values (copy 0 of 1).

use crate::replicator::{KIND_INDEX, MAX_COPIES, PARAM_COUNT, PARAM_INDEX};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new(KIND_INDEX, "component")
        .with_output("output", PortType::Channels)
        .with_channel("index")
        .with_channel("count")
        .with_channel("fraction")
        .with_param(ParamDef::new(PARAM_INDEX, ParamValue::Int(0)).range(0.0, (MAX_COPIES - 1) as f32))
        .with_param(ParamDef::new(PARAM_COUNT, ParamValue::Int(1)).range(1.0, MAX_COPIES as f32))
}

define_node!(definition);
