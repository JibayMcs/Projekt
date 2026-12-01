//! Animated value noise.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.noise", "Bruit", "Texture")
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new("scale", "Échelle", ParamValue::Float(4.0)).range(0.01, 100.0))
        .with_param(ParamDef::new("speed", "Vitesse", ParamValue::Float(0.1)).range(-10.0, 10.0))
        .with_param(ParamDef::new("seed", "Graine", ParamValue::Int(0)).range(0.0, 65535.0))
}

define_node!(definition);
