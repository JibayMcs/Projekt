//! Input of a component: its name is the component port name, its type is settable.
//! Its output (`output`, of the chosen type) leads to the nodes of the subgraph.

use crate::{NodeKindDef, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new(crate::component::KIND_INPUT, "Entrée de composant", "Composant")
        .with_param(crate::component::type_param())
        .structural()
}

define_node!(definition);
