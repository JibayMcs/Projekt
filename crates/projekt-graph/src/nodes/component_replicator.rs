//! Replicator: N copies of a template component (a sibling component), instantiated when the
//! graph is flattened for the engine (see `crate::replicator`). Its ports follow the template:
//! the same inputs, and for each output `o` a merged output `o` and one output per copy
//! (`o0`, `o1`...).

use crate::replicator::{KIND_REPLICATOR, MAX_COPIES, PARAM_COPIES, PARAM_TEMPLATE};
use crate::{NodeKindDef, ParamDef, ParamValue, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new(KIND_REPLICATOR, "component")
        .structural()
        // Id of the template component (0 = none), a component of the same level.
        .with_param(ParamDef::new(PARAM_TEMPLATE, ParamValue::Int(0)).range(0.0, 1_000_000.0))
        .with_param(ParamDef::new(PARAM_COPIES, ParamValue::Int(4)).range(1.0, MAX_COPIES as f32))
}

define_node!(definition);
