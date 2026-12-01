//! Output of a component: its name is the component port name, its type is settable.
//! Its input (`input`, of the chosen type) receives what the component exposes as output.

use crate::{NodeKindDef, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new(crate::component::KIND_OUTPUT, "Sortie de composant", "Composant")
        .with_param(crate::component::type_param())
        .structural()
}

define_node!(definition);
