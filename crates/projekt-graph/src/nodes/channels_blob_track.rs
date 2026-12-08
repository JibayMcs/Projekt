//! Blob tracking: the bright areas of a texture as channels, with an identifier that follows
//! each area from one image to the next.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("channels.blob_track", "channels")
        .with_input("input", PortType::Texture)
        // `count`, then for each slot N: blobN_active, blobN_id, blobN_x, blobN_y, blobN_size.
        .with_output("output", PortType::Channels)
        .with_output("debug", PortType::Texture)
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.5)).range(0.0, 1.0))
        // Sizes are diameters (of the disc of the same area) as a fraction of the image width.
        .with_param(ParamDef::new("min_size", ParamValue::Float(0.02)).range(0.0, 2.0))
        .with_param(ParamDef::new("max_size", ParamValue::Float(1.0)).range(0.0, 2.0))
        .with_param(ParamDef::new("max_blobs", ParamValue::Int(8)).range(1.0, 32.0))
        // Farthest a blob can move between two analyzed images and keep its identifier.
        .with_param(ParamDef::new("max_distance", ParamValue::Float(0.15)).range(0.0, 2.0))
        // How long a blob that is no longer seen keeps its slot and identifier.
        .with_param(ParamDef::new("persistence", ParamValue::Float(0.2)).range(0.0, 10.0).unit("s"))
        .with_param(ParamDef::new("analysis_width", ParamValue::Int(320)).range(32.0, 640.0).unit("px"))
}

define_node!(definition);
