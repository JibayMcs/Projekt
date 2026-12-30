//! Datamosh: reproduces datamoshing (removal of keyframes). The previous image
//! keeps being displaced by the motion of the new one: the pixels "flow".

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.datamosh", "texture").stateful()
        .with_input("input", PortType::Texture)
        // Codec vectors (`motion` output of the Video node). Without a link, the motion is
        // estimated on the GPU between the current and the previous image.
        .with_optional_input("motion", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new("freeze", ParamValue::Float(1.0))
                .range(0.0, 1.0),
        )
        .with_param(
            ParamDef::new("intensity", ParamValue::Float(1.0)).range(0.0, 2.0),
        )
        .with_param(
            ParamDef::new("amplification", ParamValue::Float(1.0))
                .range(0.0, 20.0),
        )
        .with_param(
            ParamDef::new("block_size", ParamValue::Int(0)).choices(2),
        )
        // Resolution of the image on which the motion is estimated (no effect with the
        // `motion` input). 1/8: faster and coarser estimation.
        .with_param(
            ParamDef::new("motion_quality", ParamValue::Int(1))
                .choices(2),
        )
        .with_param(
            ParamDef::new("blend",ParamValue::Float(0.0)).range(0.0, 1.0),
        )
        .with_param(
            ParamDef::new("injection", ParamValue::Float(0.0))
                .range(0.0, 1.0),
        )
        .with_param(
            ParamDef::new("smoothing", ParamValue::Float(0.5)).range(0.0, 1.0),
        )
        // While true, the current image is fed back in (keyframe): to be driven by a
        // pulse, for example a kick.
        .with_param(ParamDef::new("reset", ParamValue::Bool(false)))
}

define_node!(definition);
