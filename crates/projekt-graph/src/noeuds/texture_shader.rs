//! Shader WGSL écrit par l'utilisateur.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("texture.shader", "Shader", "Texture")
        .avec_entree_optionnelle("a", PortType::Texture)
        .avec_entree_optionnelle("b", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new(
            "code",
            "Code WGSL",
            ParamValue::Texte(
                "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(uv, 0.0, 1.0); }".into(),
            ),
        ));
    for i in 1..=4 {
        def = def.avec_parametre(ParamDef::new(&format!("p{i}"), &format!("Paramètre {i}"), ParamValue::Float(0.0)));
    }
    def
}

definir_noeud!(definition);
