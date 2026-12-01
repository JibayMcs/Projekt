//! Transform 3D: position, rotation and scale of a geometry. The vertices are not
//! copied: the transform applies to the matrix of each instance.

use super::geometry_common::{with_preview, float_param, new_node};
use crate::{NodeKindDef, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.transform")
            .with_input("input", PortType::Geometry)
            .with_param(float_param("position_x", 0.0, -1000.0, 1000.0))
            .with_param(float_param("position_y", 0.0, -1000.0, 1000.0))
            .with_param(float_param("position_z", 0.0, -1000.0, 1000.0))
            .with_param(float_param("rotation_x", 0.0, -3600.0, 3600.0).unit("°"))
            .with_param(float_param("rotation_y", 0.0, -3600.0, 3600.0).unit("°"))
            .with_param(float_param("rotation_z", 0.0, -3600.0, 3600.0).unit("°"))
            .with_param(float_param("scale", 1.0, -1000.0, 1000.0))
            .with_param(float_param("scale_x", 1.0, -1000.0, 1000.0))
            .with_param(float_param("scale_y", 1.0, -1000.0, 1000.0))
            .with_param(float_param("scale_z", 1.0, -1000.0, 1000.0)),
    )
}

define_node!(definition);
