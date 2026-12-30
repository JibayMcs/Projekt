//! Depth camera: simulated scene or recording (no real sensor is supported).

use crate::resolution::{PARAM_HEIGHT, PARAM_RESOLUTION, PARAM_WIDTH};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, ResolutionMode, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.depth_camera", "texture")
        // Depth normalized between `near` (0) and `far` (1).
        .with_output("output", PortType::Texture)
        .with_output("color", PortType::Texture)
        .with_output("channels", PortType::Channels)
        .with_channel("connected")
        .with_channel("fps")
        // Optics of `output`, read by `geometry.depth_points`.
        .with_channel("near")
        .with_channel("far")
        .with_channel("inverted")
        .with_channel("fov_x")
        .with_channel("fov_y")
        .with_channel("center_x")
        .with_channel("center_y")
        // Simulated scene, or recording file.
        .with_param(ParamDef::new("source", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("file", ParamValue::Text(String::new())).file(&["pjdepth"]))
        .with_param(ParamDef::new("active", ParamValue::Bool(true)))
        .with_param(ParamDef::new("near", ParamValue::Float(0.5)).range(0.0, 20.0).unit("m"))
        .with_param(ParamDef::new("far", ParamValue::Float(4.0)).range(0.1, 65.0).unit("m"))
        .with_param(ParamDef::new("invert", ParamValue::Bool(false)))
        .with_param(ParamDef::new("fill_holes", ParamValue::Bool(false)))
        .with_param(ParamDef::new("mirror", ParamValue::Bool(false)))
        .with_param(ParamDef::new("fit", ParamValue::Int(1)).choices(3))
        // The size of the simulated sensor by default.
        .with_param(ParamDef::new(PARAM_RESOLUTION, ParamValue::Int(ResolutionMode::Fixed as i32)).choices(3))
        .with_param(ParamDef::new(PARAM_WIDTH, ParamValue::Int(320)).range(1.0, 8192.0).unit("px"))
        .with_param(ParamDef::new(PARAM_HEIGHT, ParamValue::Int(240)).range(1.0, 8192.0).unit("px"))
}

define_node!(definition);

#[cfg(test)]
mod tests {
    #[test]
    fn depth_camera_definition() {
        let r = crate::registry();
        let d = r.get("texture.depth_camera").unwrap();
        for port in ["output", "color", "channels"] {
            assert!(d.outputs.iter().any(|p| p.name == port), "{port}");
        }
        assert_eq!(d.channels[..2], ["connected", "fps"]);
    }
}
