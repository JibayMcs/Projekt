//! Sends its input texture as a NDI source on the local network (NDI runtime loaded at run time).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("output.ndi", "output")
        .with_input("input", PortType::Texture)
        // Name seen by the receivers.
        .with_param(ParamDef::new("name", ParamValue::Text("Projekt".into())))
        .with_param(ParamDef::new("active", ParamValue::Bool(true)))
        // Size sent (0: the input's size).
        .with_param(ParamDef::new("width", ParamValue::Int(0)).range(0.0, 8192.0))
        .with_param(ParamDef::new("height", ParamValue::Int(0)).range(0.0, 8192.0))
        .with_param(ParamDef::new("fps", ParamValue::Float(60.0)).range(1.0, 240.0))
}

define_node!(definition);
