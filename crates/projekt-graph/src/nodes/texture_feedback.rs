//! Feedback: the previous image of a target node (or of its own input), without a cycle.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.feedback", "Rétroaction", "Texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        // Id of the target node (0 = none: previous image of its own input).
        .with_param(ParamDef::new("target", "Nœud cible", ParamValue::Int(0)).range(0.0, 1_000_000.0))
        .with_param(ParamDef::new("reset", "Réinitialiser", ParamValue::Bool(false)))
        // Lifetime of the previous image: it is multiplied by exp(-dt / persistence) at
        // each evaluation, hence trails of the same duration whatever the frame rate. 0 = no
        // attenuation (persistence set per image by the downstream nodes, historical behavior).
        .with_param(ParamDef::new("persistence", "Persistance (secondes)", ParamValue::Float(0.0)).range(0.0, 10.0))
}

define_node!(definition);
