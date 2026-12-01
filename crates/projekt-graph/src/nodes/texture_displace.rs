//! Displace: moves the pixels of an input according to a displacement map (luminance
//! or R and G channels), with an intensity and a direction.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.displace", "texture")
        .with_input("input", PortType::Texture)
        .with_input("map", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(
            ParamDef::new(
                "intensity",
                ParamValue::Float(0.1),
            )
            .range(-1.0, 1.0),
        )
        .with_param(
            ParamDef::new("direction", ParamValue::Float(0.0))
                .range(-360.0, 360.0)
                .unit("°"),
        )
        .with_param(
            ParamDef::new("mode", ParamValue::Int(0)).choices(2),
        )
        .with_param(ParamDef::new("edge", ParamValue::Int(2)).choices(3))
}

define_node!(definition);
