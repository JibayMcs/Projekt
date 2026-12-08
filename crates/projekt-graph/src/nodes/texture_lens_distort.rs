//! Lens distortion: radial and tangential distortion or correction (Brown-Conrady).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    let coefficient = |id: &str, limit: f32| ParamDef::new(id, ParamValue::Float(0.0)).range(-limit, limit);
    NodeKindDef::new("texture.lens_distort", "texture")
        .with_input("input", PortType::Texture)
        .with_output("output", PortType::Texture)
        // 0 correct (remove the distortion of the input), 1 distort (the exact inverse).
        .with_param(ParamDef::new("mode", ParamValue::Int(0)).choices(2))
        .with_param(coefficient("k1", 2.0))
        .with_param(coefficient("k2", 2.0))
        .with_param(coefficient("k3", 2.0))
        .with_param(coefficient("p1", 0.5))
        .with_param(coefficient("p2", 0.5))
        // Optical center, normalized (cx / width, cy / height of a calibration).
        .with_param(ParamDef::new("center", ParamValue::Vec2([0.5, 0.5])).range(-1.0, 2.0))
        // Focal length as a fraction of the image width (fx / width of a calibration).
        .with_param(ParamDef::new("focal", ParamValue::Float(0.5)).range(0.05, 10.0))
        .with_param(ParamDef::new("zoom", ParamValue::Float(1.0)).range(0.1, 10.0))
}

define_node!(definition);
