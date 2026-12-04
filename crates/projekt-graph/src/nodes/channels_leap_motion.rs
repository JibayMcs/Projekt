//! Leap Motion: hands tracked by an Ultraleap device (Gemini 5.x service, LeapC loaded at run
//! time) as the shared hand channels and skeleton (see `crate::hands`).

use crate::hands::source_node;
use crate::{NodeKindDef, ParamDef, ParamValue, define_node};

fn definition() -> NodeKindDef {
    source_node(NodeKindDef::new("channels.leap_motion", "channels"))
        // Device orientation: 0 on the desk facing up, 1 hanging facing down (Ultraleap "screen
        // top"), 2 standing and facing the performer (Ultraleap "head mounted" optimization).
        .with_param(ParamDef::new("orientation", ParamValue::Int(0)).choices(3))
        // Interaction volume in the device frame, millimetres (y: distance from the sensor).
        .with_param(ParamDef::new("leap_volume_min", ParamValue::Vec3([-200.0, 80.0, -150.0])).range(-1000.0, 1000.0).unit("mm"))
        .with_param(ParamDef::new("leap_volume_max", ParamValue::Vec3([200.0, 450.0, 150.0])).range(-1000.0, 1000.0).unit("mm"))
}

define_node!(definition);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leap_motion_is_a_hand_source_with_its_own_parameters() {
        let def = definition();
        assert_eq!(def.outputs[0].type_, crate::PortType::Channels);
        assert!(def.output(crate::hands::SKELETON).is_some());
        for p in ["orientation", "leap_volume_min", "leap_volume_max", crate::hands::param::DEMO] {
            assert!(def.params.iter().any(|d| d.id == p), "{p} missing");
        }
    }
}
