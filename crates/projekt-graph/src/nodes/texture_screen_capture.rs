//! Live capture of a screen or a window (X11, or desktop portal and PipeWire, on Linux, DXGI and GDI on Windows).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.screen_capture", "texture")
        .with_output("output", PortType::Texture)
        // Frames captured per second, and 1 while the source is captured.
        .with_output("channels", PortType::Channels)
        .with_channel("fps")
        .with_channel("connected")
        // `screen: <name or number>` or `window: <title or part of it>`; empty: primary screen.
        // Linux: `portal` or `portal: <label>`, chosen in the dialog of the desktop.
        .with_param(ParamDef::new("source", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("active", ParamValue::Bool(true)))
        .with_param(ParamDef::new("cursor", ParamValue::Bool(true)))
        .with_param(ParamDef::new("max_fps", ParamValue::Float(30.0)).range(1.0, 240.0).unit("/s"))
        // Region in pixels of the source; a zero width or height extends to the edge.
        .with_param(ParamDef::new("region_x", ParamValue::Int(0)).range(0.0, 16384.0).unit("px"))
        .with_param(ParamDef::new("region_y", ParamValue::Int(0)).range(0.0, 16384.0).unit("px"))
        .with_param(ParamDef::new("region_width", ParamValue::Int(0)).range(0.0, 16384.0).unit("px"))
        .with_param(ParamDef::new("region_height", ParamValue::Int(0)).range(0.0, 16384.0).unit("px"))
        .with_param(ParamDef::new("fit", ParamValue::Int(0)).choices(3))
}

define_node!(definition);

#[cfg(test)]
mod tests {
    #[test]
    fn screen_capture_definition() {
        let r = crate::registry();
        let d = r.get("texture.screen_capture").unwrap();
        assert_eq!(d.channels, ["fps", "connected"]);
        assert!(d.outputs.iter().any(|p| p.name == "output"));
        assert!(d.outputs.iter().any(|p| p.name == "channels"));
        for p in ["source", "active", "cursor", "max_fps", "region_x", "region_y", "region_width", "region_height", "fit"] {
            assert!(d.param(p).is_some(), "{p}");
        }
    }
}
