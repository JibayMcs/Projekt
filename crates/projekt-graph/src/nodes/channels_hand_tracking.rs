//! Camera hand tracking: hands found by a local model (MediaPipe Hands, run on the CPU by the
//! engine) in any texture (camera, video, NDI...). Same outputs, channels and common parameters
//! as every hand source (see [`crate::hands`]).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node, hands};

/// Image to search for hands in (optional input).
pub const INPUT: &str = "input";

/// Ids of the parameters specific to this source.
pub mod param {
    /// Selfie view: the input is flipped horizontally before tracking (a webcam facing the
    /// performer), so that the right hand is on the right and is recognized as the right hand.
    pub const MIRROR: &str = "mirror";
    /// Most hands tracked at once (1 or 2).
    pub const MAX_HANDS: &str = "max_hands";
    /// Lowest palm detection score (0..1) to start tracking a hand.
    pub const DETECTION_THRESHOLD: &str = "detection_threshold";
    /// Lowest hand presence score (0..1) of the landmark model to keep tracking a hand.
    pub const PRESENCE_THRESHOLD: &str = "presence_threshold";
}

fn definition() -> NodeKindDef {
    hands::source_node(NodeKindDef::new("channels.hand_tracking", "channels"))
        // Optional: the demo mode runs without an image.
        .with_optional_input(INPUT, PortType::Texture)
        .with_param(ParamDef::new(param::MIRROR, ParamValue::Bool(true)))
        .with_param(ParamDef::new(param::MAX_HANDS, ParamValue::Int(2)).range(1.0, 2.0))
        .with_param(ParamDef::new(param::DETECTION_THRESHOLD, ParamValue::Float(0.5)).range(0.05, 0.99))
        .with_param(ParamDef::new(param::PRESENCE_THRESHOLD, ParamValue::Float(0.5)).range(0.05, 0.99))
}

define_node!(definition);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hand_tracking_definition() {
        let r = crate::registry();
        let d = r.get("channels.hand_tracking").unwrap();
        assert_eq!(d.category, projekt_i18n::translate("category.channels", &[]));
        assert!(!d.label.is_empty() && !d.label.starts_with("node."), "label: {}", d.label);
        assert_eq!(d.outputs[0].name, hands::OUTPUT);
        assert_eq!(d.output(hands::SKELETON).map(|p| p.type_), Some(PortType::Texture));
        assert_eq!(d.channels, hands::channel_names());
        assert!(d.inputs.iter().any(|p| p.name == INPUT && p.type_ == PortType::Texture));
        for p in hands::PARAMS.iter().chain(&[param::MIRROR, param::MAX_HANDS, param::DETECTION_THRESHOLD, param::PRESENCE_THRESHOLD]) {
            let def = d.param(p).unwrap_or_else(|| panic!("{p}"));
            assert!(!def.label.is_empty() && !def.label.starts_with("param.") && !def.label.starts_with("node."), "label of {p}: {}", def.label);
        }
        assert_eq!(d.param(param::MIRROR).unwrap().default, ParamValue::Bool(true));
    }
}
