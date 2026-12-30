//! Time cache (Time Machine): circular buffer of past frames kept on the GPU.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.time_cache", "texture").stateful()
        .with_input("input", PortType::Texture)
        // Per-pixel delay map: luminance 0..1 is scaled by `delay` (slit-scan, echoes).
        .with_optional_input("delay_map", PortType::Texture)
        .with_output("output", PortType::Texture)
        // Number of frames kept in the circular buffer.
        .with_param(ParamDef::new("frames", ParamValue::Int(32)).range(2.0, 128.0))
        // Resolution of the cached frames, as a fraction of the output resolution.
        .with_param(ParamDef::new("cache_scale", ParamValue::Float(0.5)).range(0.1, 1.0))
        // Delay in frames (maximum delay when a delay map is linked).
        .with_param(ParamDef::new("delay", ParamValue::Float(0.0)).range(0.0, 127.0))
        // Blend between the two nearest frames for a fractional delay.
        .with_param(ParamDef::new("interpolate", ParamValue::Bool(true)))
        // Stop recording: the buffer keeps its content.
        .with_param(ParamDef::new("freeze", ParamValue::Bool(false)))
        // Largest memory the ring may hold, in megabytes: beyond it the node reports an error.
        .with_param(ParamDef::new("memory_limit", ParamValue::Int(2048)).range(64.0, 16384.0).unit("Mo"))
}

define_node!(definition);
