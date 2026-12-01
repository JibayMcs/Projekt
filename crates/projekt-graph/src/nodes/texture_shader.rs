//! WGSL shader written by the user.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("texture.shader", "Shader", "Texture")
        .with_optional_input("a", PortType::Texture)
        .with_optional_input("b", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new(
            "code",
            "Code WGSL",
            ParamValue::Text(
                "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(uv, 0.0, 1.0); }".into(),
            ),
        ));
    for i in 1..=8 {
        def = def.with_param(ParamDef::new(&format!("p{i}"), &format!("Paramètre {i}"), ParamValue::Float(0.0)));
    }
    for (i, name) in [(1, "Couleur 1"), (2, "Couleur 2")] {
        def = def.with_param(ParamDef::new(&format!("c{i}"), name, ParamValue::Color([1.0, 1.0, 1.0, 1.0])));
    }
    def
}

define_node!(definition);
