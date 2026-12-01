//! Camera 3D: a Channels node that describes an orbital camera (azimuth, elevation, distance,
//! field of view, target) and its automatic motion. Its channels drive the 3D nodes
//! linked to its `camera` input (relief, lidar), so that several nodes follow the same view.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Adds the common camera params (Camera 3D, Relief 3D, Lidar), in the same order
/// and with the same ids: a 3D node reads the channels of the Camera 3D under the
/// same names.
pub(crate) fn add_camera_params(def: NodeKindDef) -> NodeKindDef {
    def.with_param(
        ParamDef::new("azimuth", "Azimut (-360 à 360 degrés)", ParamValue::Float(25.0))
            .range(-360.0, 360.0)
            .unit("°"),
    )
    .with_param(
        ParamDef::new("elevation", "Élévation (-89 à 89 degrés)", ParamValue::Float(20.0))
            .range(-89.0, 89.0)
            .unit("°"),
    )
    .with_param(ParamDef::new("distance", "Distance (0,1 à 100)", ParamValue::Float(3.0)).range(0.1, 100.0))
    .with_param(
        ParamDef::new("fov", "Champ de vision (5 à 120 degrés)", ParamValue::Float(45.0))
            .range(5.0, 120.0)
            .unit("°"),
    )
    .with_param(ParamDef::new("target_x", "Cible X", ParamValue::Float(0.0)).range(-100.0, 100.0))
    .with_param(ParamDef::new("target_y", "Cible Y", ParamValue::Float(0.0)).range(-100.0, 100.0))
    .with_param(ParamDef::new("target_z", "Cible Z", ParamValue::Float(0.0)).range(-100.0, 100.0))
    .with_param(
        ParamDef::new(
            "rotation",
            "Rotation automatique (degrés par seconde)",
            ParamValue::Float(0.0),
        )
        .range(-360.0, 360.0)
        .unit("°/s"),
    )
}

fn definition() -> NodeKindDef {
    let def = NodeKindDef::new("channels.camera3d", "Caméra 3D", "Canaux").with_channel("azimuth").with_channel("elevation").with_channel("distance").with_channel("fov").with_channel("target_x").with_channel("target_y").with_channel("target_z").with_output("output", PortType::Channels);
    add_camera_params(def)
}

define_node!(definition);
