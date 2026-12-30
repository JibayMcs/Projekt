//! Aligned Projector: a Channels node that finds a projector (position, orientation, focal length,
//! lens shift) from pairs "point of the 3D model, position on the projected image". Its channels
//! are those of Camera 3D, for the `camera` input of a Render 3D, plus `exact_camera`, `error`
//! (mean error in pixels) and `valid`.

use crate::camera::{CameraSettings, EXACT_CAMERA_CHANNEL};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("channels.projector_align", "channels");
    for name in CameraSettings::NAMES.into_iter().chain([EXACT_CAMERA_CHANNEL, "error", "valid"]) {
        def = def.with_channel(name);
    }
    def.with_output("output", PortType::Channels)
        // JSON, see `crate::projector_solve`.
        .with_param(ParamDef::new("pairs", ParamValue::Text(String::new())).multiline())
        .with_param(ParamDef::new("width", ParamValue::Int(1920)).range(16.0, 16384.0).unit("px"))
        .with_param(ParamDef::new("height", ParamValue::Int(1080)).range(16.0, 16384.0).unit("px"))
        // Known values are kept, the others are found.
        .with_param(ParamDef::new("lock_fov", ParamValue::Bool(false)))
        .with_param(ParamDef::new("fov", ParamValue::Float(30.0)).range(1.0, 150.0).unit("°"))
        .with_param(ParamDef::new("lock_shift", ParamValue::Bool(false)))
        .with_param(ParamDef::new("shift_x", ParamValue::Float(0.0)).range(-2.0, 2.0))
        .with_param(ParamDef::new("shift_y", ParamValue::Float(0.0)).range(-2.0, 2.0))
        .with_param(ParamDef::new("tolerance", ParamValue::Float(5.0)).range(0.1, 100.0).unit("px"))
}

define_node!(definition);
