//! Output to the screen (output window, projector, windowless rendering).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Param `screen`: screen of the fullscreen output window (0: the one where
/// the window is; n: the n-th detected screen). Each output node has its own window.
pub const PARAM_SCREEN: &str = "screen";

fn definition() -> NodeKindDef {
    NodeKindDef::new("output.screen", "Sortie écran", "Sortie")
        .with_input("input", PortType::Texture)
        .with_param(ParamDef::new(PARAM_SCREEN, "Écran", ParamValue::Int(0)).range(0.0, 32.0))
}

define_node!(definition);
