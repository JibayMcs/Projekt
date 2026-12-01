//! Merge: several geometries joined into a single mesh (the instances of each input
//! are applied to the vertices, their color is not kept).

use super::geometry_common::{with_preview, new_node};
use crate::{NodeKindDef, PortType, define_node};

fn definition() -> NodeKindDef {
    with_preview(
        new_node("geometry.merge", "Fusion")
            .with_input("a", PortType::Geometry)
            .with_optional_input("b", PortType::Geometry)
            .with_optional_input("c", PortType::Geometry)
            .with_optional_input("d", PortType::Geometry),
    )
}

define_node!(definition);
