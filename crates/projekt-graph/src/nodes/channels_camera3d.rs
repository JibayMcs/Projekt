//! Camera 3D: a Channels node that describes an orbital camera (azimuth, elevation, distance,
//! field of view, target, roll, lens shift) and its motion (automatic rotation, keyframed trajectory). Its channels drive the 3D nodes
//! linked to its `camera` input (relief, lidar), so that several nodes follow the same view.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Adds the common camera params (Camera 3D, Relief 3D, Lidar), in the same order
/// and with the same ids: a 3D node reads the channels of the Camera 3D under the
/// same names.
pub(crate) fn add_camera_params(def: NodeKindDef) -> NodeKindDef {
    def.with_param(
        ParamDef::new("azimuth", ParamValue::Float(25.0))
            .range(-360.0, 360.0)
            .unit("°"),
    )
    .with_param(
        ParamDef::new("elevation", ParamValue::Float(20.0))
            .range(-89.0, 89.0)
            .unit("°"),
    )
    .with_param(ParamDef::new("distance", ParamValue::Float(3.0)).range(0.1, 100.0))
    .with_param(
        ParamDef::new("fov", ParamValue::Float(45.0))
            .range(5.0, 120.0)
            .unit("°"),
    )
    .with_param(
        ParamDef::new("roll", ParamValue::Float(0.0))
            .range(-180.0, 180.0)
            .unit("°"),
    )
    // Lens shift in image sizes, see `crate::camera::CameraSettings::shift_x`.
    .with_param(ParamDef::new("shift_x", ParamValue::Float(0.0)).range(-2.0, 2.0))
    .with_param(ParamDef::new("shift_y", ParamValue::Float(0.0)).range(-2.0, 2.0))
    .with_param(ParamDef::new("target_x", ParamValue::Float(0.0)).range(-100.0, 100.0))
    .with_param(ParamDef::new("target_y", ParamValue::Float(0.0)).range(-100.0, 100.0))
    .with_param(ParamDef::new("target_z", ParamValue::Float(0.0)).range(-100.0, 100.0))
    .with_param(
        ParamDef::new(
            "rotation",
            ParamValue::Float(0.0),
        )
        .range(-360.0, 360.0)
        .unit("°/s"),
    )
    // Saved viewpoints (JSON, see `crate::camera`): edited by the app, no effect on the render.
    .with_param(ParamDef::new("views", ParamValue::Text(String::new())).hidden())
}

fn definition() -> NodeKindDef {
    let def = NodeKindDef::new("channels.camera3d", "channels").with_channel("azimuth").with_channel("elevation").with_channel("distance").with_channel("fov").with_channel("target_x").with_channel("target_y").with_channel("target_z").with_channel("roll").with_channel("shift_x").with_channel("shift_y").with_output("output", PortType::Channels);
    // Keyframed trajectory (JSON, see `crate::camera`): empty, the parameters drive the camera.
    add_camera_params(def).with_param(ParamDef::new("path", ParamValue::Text(String::new())).hidden())
}

define_node!(definition);
