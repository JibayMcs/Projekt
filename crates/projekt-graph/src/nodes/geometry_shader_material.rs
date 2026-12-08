//! Shader Material: dresses a geometry with a material written in WGSL
//! (`fn material(s: Surface) -> vec4<f32>`), with eight values and two colors to modulate.

use super::geometry_common::{OUTPUT, float_param};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

/// Code of a new node: the surface color unchanged.
pub const DEFAULT_CODE: &str = r#"fn material(s: Surface) -> vec4<f32> {
    return s.couleur;
}
"#;

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("geometry.shader_material", "geometry")
        .with_input("geometry", PortType::Geometry)
        .with_optional_input("color", PortType::Texture)
        .with_optional_input("emission", PortType::Texture)
        .with_optional_input("displacement", PortType::Texture)
        .with_optional_input("tex1", PortType::Texture)
        .with_optional_input("tex2", PortType::Texture)
        .with_optional_input("tex3", PortType::Texture)
        .with_optional_input("tex4", PortType::Texture)
        .with_output(OUTPUT, PortType::Geometry)
        .with_param(ParamDef::new("code", ParamValue::Text(DEFAULT_CODE.into())))
        .with_param(ParamDef::new("color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(ParamDef::new("emission_color", ParamValue::Color([1.0, 1.0, 1.0, 1.0])))
        .with_param(float_param("emission_intensity", 0.0, 0.0, 100.0))
        .with_param(float_param("roughness", 0.5, 0.0, 1.0))
        // 0: dielectric (plastic, stone...), 1: metal (no diffuse part, tinted reflections).
        .with_param(float_param("metallic", 0.0, 0.0, 1.0))
        .with_param(float_param("displacement", 0.0, -100.0, 100.0));
    for i in 1..=8 {
        def = def.with_param(ParamDef::new(&format!("p{i}"), ParamValue::Float(0.0)));
    }
    for i in 1..=2 {
        def = def.with_param(ParamDef::new(&format!("c{i}"), ParamValue::Color([1.0, 1.0, 1.0, 1.0])));
    }
    def
}

define_node!(definition);
