//! GLSL 450 fragment written by the user, translated by naga.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, define_node};

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("texture.glsl", "GLSL", "Texture")
        .with_optional_input("a", PortType::Texture)
        .with_optional_input("b", PortType::Texture)
        .with_output("output", PortType::Texture)
        .with_param(ParamDef::new(
            "code",
            "Code GLSL",
            ParamValue::Text(
                "vec4 image(vec2 uv, float t) { return vec4(uv, 0.0, 1.0); }".into(),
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
