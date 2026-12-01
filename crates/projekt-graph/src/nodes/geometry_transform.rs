//! Transform 3D: position, rotation and scale of a geometry. The vertices are not
//! copied: the transform applies to the matrix of each instance.

use super::geometry_common::{with_preview, float_param, new_node};
use crate::{NodeKindDef, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.transform", "Transformation 3D")
            .with_input("input", PortType::Geometry)
            .with_param(float_param("position_x", "Position X", 0.0, -1000.0, 1000.0))
            .with_param(float_param("position_y", "Position Y", 0.0, -1000.0, 1000.0))
            .with_param(float_param("position_z", "Position Z", 0.0, -1000.0, 1000.0))
            .with_param(float_param("rotation_x", "Rotation X (degrés)", 0.0, -3600.0, 3600.0).unit("°"))
            .with_param(float_param("rotation_y", "Rotation Y (degrés)", 0.0, -3600.0, 3600.0).unit("°"))
            .with_param(float_param("rotation_z", "Rotation Z (degrés)", 0.0, -3600.0, 3600.0).unit("°"))
            .with_param(float_param("scale", "Échelle uniforme", 1.0, -1000.0, 1000.0))
            .with_param(float_param("scale_x", "Échelle X", 1.0, -1000.0, 1000.0))
            .with_param(float_param("scale_y", "Échelle Y", 1.0, -1000.0, 1000.0))
            .with_param(float_param("scale_z", "Échelle Z", 1.0, -1000.0, 1000.0)),
    )
}

define_node!(definition);
