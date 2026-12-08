//! Sends the channels of its input to lights as DMX universes, over Art-Net or sACN.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    NodeKindDef::new("output.dmx", "output")
        .with_input("input", PortType::Channels)
        .with_output("output", PortType::Channels)
        .with_param(ParamDef::new("active", ParamValue::Bool(true)))
        // 0: Art-Net 4, 1: sACN (E1.31).
        .with_param(ParamDef::new("protocol", ParamValue::Int(0)).choices(2))
        // Empty: Art-Net broadcast or sACN multicast.
        .with_param(ParamDef::new("host", ParamValue::Text(String::new())))
        // First universe (Art-Net: 0 to 32767, sACN: 1 to 63999).
        .with_param(ParamDef::new("universe", ParamValue::Int(1)).range(0.0, 63999.0))
        // 0: channels taken in order, 1: channels named `ch<n>`.
        .with_param(ParamDef::new("mapping", ParamValue::Int(0)).choices(2))
        .with_param(ParamDef::new("address", ParamValue::Int(1)).range(1.0, 512.0))
        // Last slot of each universe before moving to the next one.
        .with_param(ParamDef::new("last_slot", ParamValue::Int(512)).range(1.0, 512.0))
        .with_param(ParamDef::new("sixteen_bit", ParamValue::Bool(false)))
        .with_param(ParamDef::new("rate", ParamValue::Float(40.0)).range(1.0, 44.0).unit("Hz"))
        // sACN only.
        .with_param(ParamDef::new("priority", ParamValue::Int(100)).range(0.0, 200.0))
}

define_node!(definition);
