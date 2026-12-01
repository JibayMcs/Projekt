//! Live input of a camera or an HDMI capture card (V4L2 on Linux, Media Foundation on Windows).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.camera", "texture")
        .with_output("output", PortType::Texture)
        // Frames received per second, and 1 while the device streams (0 when unplugged).
        .with_output("channels", PortType::Channels)
        .with_channel("fps")
        .with_channel("connected")
        // Device name (empty: the first one); an unknown name waits for the device.
        .with_param(ParamDef::new("device", ParamValue::Text(String::new())))
        // Requested mode, `1920x1080@60 MJPEG` (every part optional, empty: the best one).
        .with_param(ParamDef::new("format", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("active", ParamValue::Bool(true)))
        .with_param(ParamDef::new("mirror", ParamValue::Bool(false)))
        .with_param(ParamDef::new("fit", ParamValue::Int(0)).choices(3))
        // YUV matrix and range: automatic (driver, else by height), or forced.
        .with_param(ParamDef::new("color_matrix", ParamValue::Int(0)).choices(3))
        .with_param(ParamDef::new("color_range", ParamValue::Int(0)).choices(3))
}

define_node!(definition);

#[cfg(test)]
mod tests {
    #[test]
    fn camera_definition() {
        let r = crate::registry();
        let d = r.get("texture.camera").unwrap();
        assert_eq!(d.channels, ["fps", "connected"]);
        assert!(d.outputs.iter().any(|p| p.name == "output"));
        assert!(d.outputs.iter().any(|p| p.name == "channels"));
        for p in ["device", "format", "active", "mirror", "fit", "color_matrix", "color_range"] {
            assert!(d.param(p).is_some(), "{p}");
        }
    }
}
