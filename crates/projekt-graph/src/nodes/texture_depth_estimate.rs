//! Depth estimated by a neural network from any texture (camera, video, NDI...).
//!
//! `depth` is a relative depth without unit: near black (0) and far white (1), the convention of
//! the other depth nodes, or the opposite with `invert`. The channels say how the estimation goes:
//! `fps` (depth maps per second), `latency` (milliseconds from the picture to its depth) and
//! `ready` (1 once a depth map exists). Offline, `fps` and `latency` are 0: an export does not
//! depend on the speed of the machine.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Ids of the parameters.
pub mod param {
    /// Shorter side of the picture given to the model: 252, 378 or 518 pixels.
    pub const RESOLUTION: &str = "resolution";
    /// Time constant of the smoothing of the depth, seconds (0: none).
    pub const SMOOTHING: &str = "smoothing";
    /// Depth that becomes black, and depth that becomes white, between the nearest (0) and the
    /// farthest (1) of the picture.
    pub const NEAR: &str = "near";
    pub const FAR: &str = "far";
    /// Time constant of the smoothing of the normalization (nearest and farthest), seconds.
    pub const RANGE_SMOOTHING: &str = "range_smoothing";
    pub const INVERT: &str = "invert";
    /// Most depth maps per second, live.
    pub const MAX_RATE: &str = "max_rate";
    /// Graphics card or processor.
    pub const ACCELERATOR: &str = "accelerator";
}

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.depth_estimate", "texture").stateful()
        .with_input("input", PortType::Texture)
        .with_output("depth", PortType::Texture)
        .with_output("channels", PortType::Channels)
        .with_channel("fps")
        .with_channel("latency")
        .with_channel("ready")
        .with_param(ParamDef::new(param::RESOLUTION, ParamValue::Int(1)).choices(3))
        .with_param(ParamDef::new(param::SMOOTHING, ParamValue::Float(0.0)).range(0.0, 2.0).unit("s"))
        .with_param(ParamDef::new(param::NEAR, ParamValue::Float(0.0)).range(0.0, 1.0))
        .with_param(ParamDef::new(param::FAR, ParamValue::Float(1.0)).range(0.0, 1.0))
        .with_param(ParamDef::new(param::RANGE_SMOOTHING, ParamValue::Float(0.5)).range(0.0, 5.0).unit("s"))
        .with_param(ParamDef::new(param::INVERT, ParamValue::Bool(false)))
        .with_param(ParamDef::new(param::MAX_RATE, ParamValue::Int(15)).range(1.0, 30.0))
        .with_param(ParamDef::new(param::ACCELERATOR, ParamValue::Int(0)).choices(2))
}

define_node!(definition);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_estimate_definition() {
        let r = crate::registry();
        let d = r.get("texture.depth_estimate").unwrap();
        assert_eq!(d.outputs[0].name, "depth");
        assert_eq!(d.channels, ["fps", "latency", "ready"]);
        assert!(!d.label.is_empty() && !d.label.starts_with("node."), "label: {}", d.label);
        for p in &d.params {
            assert!(!p.label.is_empty() && !p.label.starts_with("node.") && !p.label.starts_with("param."), "label of {}: {}", p.id, p.label);
        }
    }
}
