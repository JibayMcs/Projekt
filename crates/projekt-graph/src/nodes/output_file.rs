//! Records its input texture into a video file (or a PNG sequence) while the project plays
//! (docs/export-video.md).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("output.file", "output")
        .with_input("input", PortType::Texture)
        // Recording in progress: true starts a new file, false closes it.
        .with_param(ParamDef::new("recording", ParamValue::Bool(false)))
        // Folder of the recordings, relative to the project file.
        .with_param(ParamDef::new("folder", ParamValue::Text("recordings".into())).folder())
        // Start of the file name, followed by the date and time.
        .with_param(ParamDef::new("name", ParamValue::Text("projekt".into())))
        // Auto, H.264, HEVC, AV1, VP9, ProRes, PNG sequence (`projekt_video::export::Codec`).
        .with_param(ParamDef::new("codec", ParamValue::Int(0)).choices(7))
        .with_param(ParamDef::new("fps", ParamValue::Float(60.0)).range(1.0, 240.0))
        // Size written (0: the input's size).
        .with_param(ParamDef::new("width", ParamValue::Int(0)).range(0.0, 8192.0))
        .with_param(ParamDef::new("height", ParamValue::Int(0)).range(0.0, 8192.0))
        // Video bit rate in Mbit/s (0: from the size and the rate).
        .with_param(ParamDef::new("bitrate", ParamValue::Float(0.0)).range(0.0, 400.0))
        // Sound: none, the sound played by the machine.
        .with_param(ParamDef::new("audio", ParamValue::Int(0)).choices(2))
}

define_node!(definition);

#[cfg(test)]
mod tests {
    #[test]
    fn file_output_definition() {
        let r = crate::registry();
        let d = r.get("output.file").unwrap();
        assert!(d.inputs.iter().any(|p| p.name == "input"));
        for p in ["recording", "folder", "name", "codec", "fps", "width", "height", "bitrate", "audio"] {
            assert!(d.param(p).is_some(), "{p}");
        }
    }
}
