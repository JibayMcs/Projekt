//! SSAO: screen-space ambient occlusion computed from the linear depth published by Render 3D
//! (`depth` output), with a depth-aware (bilateral) blur. Darkens creases and contacts.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.ssao", "texture")
        .with_input("depth", PortType::Texture)
        .with_optional_input("image", PortType::Texture)
        // The camera of the Render 3D that produced the depth (its channels); without it, the
        // parameters below are used.
        .with_optional_input("camera", PortType::Channels)
        .with_output("output", PortType::Texture)
        // Must match the Render 3D node that produced the depth.
        .with_param(ParamDef::new("near", ParamValue::Float(0.05)).range(0.0001, 100.0))
        .with_param(ParamDef::new("far", ParamValue::Float(200.0)).range(1.0, 100000.0))
        // Field of view and lens shift: read from the `camera` input when it provides them, as the Render 3D does.
        .with_param(ParamDef::new("fov", ParamValue::Float(45.0)).range(5.0, 120.0).unit("°"))
        .with_param(ParamDef::new("shift_x", ParamValue::Float(0.0)).range(-2.0, 2.0))
        .with_param(ParamDef::new("shift_y", ParamValue::Float(0.0)).range(-2.0, 2.0))
        .with_param(ParamDef::new("radius", ParamValue::Float(0.5)).range(0.01, 50.0))
        .with_param(ParamDef::new("intensity", ParamValue::Float(1.0)).range(0.0, 4.0))
        .with_param(ParamDef::new("bias", ParamValue::Float(0.02)).range(0.0, 1.0))
        .with_param(ParamDef::new("samples", ParamValue::Int(12)).range(4.0, 32.0))
        .with_param(ParamDef::new("blur", ParamValue::Float(2.0)).range(0.0, 8.0).unit("px"))
        .with_param(ParamDef::new("show_occlusion", ParamValue::Bool(false)))
}

define_node!(definition);
