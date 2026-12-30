//! Points of a geometry written into textures: positions and colors, one texel per point.

use crate::resolution::{PARAM_HEIGHT, PARAM_RESOLUTION, PARAM_WIDTH};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, ResolutionMode, define_node};

fn definition() -> NodeKindDef {
    let side = |id: &str| ParamDef::new(id, ParamValue::Int(256)).range(1.0, 8192.0).unit("px");
    NodeKindDef::new("geometry.points_to_texture", "geometry")
        .with_input("input", PortType::Geometry)
        .with_output("output", PortType::Texture)
        .with_output("colors", PortType::Texture)
        .with_output("channels", PortType::Channels)
        // Data size from the number of points; off: the resolution of the node.
        .with_param(ParamDef::new("auto_size", ParamValue::Bool(true)))
        // Raw positions, or normalized in their bounding box.
        .with_param(ParamDef::new("positions", ParamValue::Int(0)).choices(2))
        // A fixed resolution by default: the project resolution would hold millions of texels.
        .with_param(ParamDef::new(PARAM_RESOLUTION, ParamValue::Int(ResolutionMode::Fixed as i32)).choices(3))
        .with_param(side(PARAM_WIDTH))
        .with_param(side(PARAM_HEIGHT))
}

define_node!(definition);
