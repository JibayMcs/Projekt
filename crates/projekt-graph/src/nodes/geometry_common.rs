//! Building blocks shared by the Geometry nodes (this file declares no node): the
//! `preview` output (texture), its params and the instance color.
//!
//! Each Geometry node draws its result (shaded or wireframe, slowly rotating) into
//! a small texture, which the editor shows on the node as for a Texture node. The
//! default resolution is therefore fixed at 256 x 256 in 8 bits: a preview does not need
//! the project resolution.

use crate::resolution::{PARAM_FORMAT, PARAM_HEIGHT, PARAM_WIDTH, PARAM_RESOLUTION};
use crate::{ResolutionMode, NodeKindDef, ParamDef, ParamValue, PortType};

/// Name of the Geometry output of all Geometry nodes.
pub(crate) const OUTPUT: &str = "output";

/// Adds the `preview` output (the `output` Geometry output is already added by the caller) and the
/// preview params, after the node's own params.
pub(crate) fn with_preview(def: NodeKindDef) -> NodeKindDef {
    def.with_output("preview", PortType::Texture)
        .with_param(ParamDef::new("preview_mode", ParamValue::Int(0)).choices(2))
        .with_param(
            ParamDef::new(PARAM_RESOLUTION, ParamValue::Int(ResolutionMode::Fixed as i32))
                .choices(3),
        )
        .with_param(ParamDef::new(PARAM_WIDTH, ParamValue::Int(256)).range(1.0, 8192.0).unit("px"))
        .with_param(ParamDef::new(PARAM_HEIGHT, ParamValue::Int(256)).range(1.0, 8192.0).unit("px"))
        .with_param(
            ParamDef::new(PARAM_FORMAT, ParamValue::Int(1)).choices(2),
        )
}

/// Geometry node without a Geometry input: outputs `output` (Geometry) and `preview`.
pub(crate) fn new_node(id: &str) -> NodeKindDef {
    NodeKindDef::new(id, "geometry").with_output(OUTPUT, PortType::Geometry)
}

/// A bounded float.
pub(crate) fn float_param(id: &str, default: f32, min: f32, max: f32) -> ParamDef {
    ParamDef::new(id, ParamValue::Float(default)).range(min, max)
}

/// A bounded integer.
pub(crate) fn int_param(id: &str, default: i32, min: i32, max: i32) -> ParamDef {
    ParamDef::new(id, ParamValue::Int(default)).range(min as f32, max as f32)
}
