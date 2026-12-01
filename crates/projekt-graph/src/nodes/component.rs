//! Component: a node that contains a subgraph (see `crate::component`). Its ports
//! are defined by the `component.input` and `component.output` nodes it contains.

use crate::{NodeKindDef, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new(crate::component::KIND_COMPONENT, "Composant", "Composant").structural()
}

define_node!(definition);
