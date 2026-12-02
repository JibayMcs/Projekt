//! Writes its input texture into a v4l2loopback device (Linux only): a virtual webcam.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("output.v4l2loopback", "output")
        .with_input("input", PortType::Texture)
        // `/dev/videoN` or the card name (empty: the first v4l2loopback device).
        .with_param(ParamDef::new("device", ParamValue::Text(String::new())))
        .with_param(ParamDef::new("active", ParamValue::Bool(true)))
        // Size written (0: the input's size); the width is rounded down to an even number.
        .with_param(ParamDef::new("width", ParamValue::Int(1280)).range(0.0, 8192.0))
        .with_param(ParamDef::new("height", ParamValue::Int(720)).range(0.0, 8192.0))
        .with_param(ParamDef::new("fps", ParamValue::Float(30.0)).range(1.0, 240.0))
}

define_node!(definition);
