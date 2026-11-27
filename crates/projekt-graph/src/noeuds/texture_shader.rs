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
    for i in 1..=8 {
        def = def.avec_parametre(ParamDef::new(&format!("p{i}"), &format!("Paramètre {i}"), ParamValue::Float(0.0)));
    }
    for (i, nom) in [(1, "Couleur 1"), (2, "Couleur 2")] {
        def = def.avec_parametre(ParamDef::new(&format!("c{i}"), nom, ParamValue::Couleur([1.0, 1.0, 1.0, 1.0])));
    }
    def
}

definir_noeud!(definition);
