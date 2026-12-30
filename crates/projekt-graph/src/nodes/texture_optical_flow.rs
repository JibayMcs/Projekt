//! Optical flow: motion between the current and the previous image of an input (video,
//! camera, render), estimated on the GPU by a pyramidal Lucas-Kanade.
//!
//! Outputs: `flow` (RG vector, encoding chosen by `encoding`: the RG map of `texture.displace`,
//! the `motion` input of `texture.datamosh`, or uv units), `preview` (color wheel: hue = direction,
//! brightness = speed) and the channels `motion`, `motion_x`, `motion_y` (also readable through
//! the `channels` port).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.optical_flow", "texture").stateful()
        .with_input("input", PortType::Texture)
        .with_output("flow", PortType::Texture)
        .with_output("preview", PortType::Texture)
        .with_output("channels", PortType::Channels)
        // Resolution of the estimation: 1/2 or 1/4 of the input.
        .with_param(ParamDef::new("working_resolution", ParamValue::Int(1)).choices(2))
        // Pyramid levels (each one halves the resolution): larger motions with more levels.
        .with_param(ParamDef::new("levels", ParamValue::Int(4)).range(1.0, 6.0))
        // Radius of the Lucas-Kanade window, in pixels of the level (1: 3x3 ... 3: 7x7).
        .with_param(ParamDef::new("window", ParamValue::Int(2)).range(1.0, 3.0))
        .with_param(ParamDef::new("iterations", ParamValue::Int(3)).range(1.0, 8.0))
        // Time constant of the temporal smoothing, in seconds (0: none).
        .with_param(ParamDef::new("smoothing", ParamValue::Float(0.05)).range(0.0, 2.0).unit("s"))
        // Noise threshold: speeds below it are zeroed, in input pixels per frame at 60 fps.
        .with_param(ParamDef::new("threshold", ParamValue::Float(0.3)).range(0.0, 10.0).unit("px"))
        .with_param(ParamDef::new("encoding", ParamValue::Int(0)).choices(3))
        // Vector of `flow`: displacement between two source frames, or brought back to 60 fps.
        .with_param(ParamDef::new("rate", ParamValue::Int(0)).choices(2))
        // Speed shown at full brightness in `preview`, in input pixels per frame at 60 fps.
        .with_param(ParamDef::new("preview_range", ParamValue::Float(8.0)).range(0.1, 100.0).unit("px"))
}

define_node!(definition);
