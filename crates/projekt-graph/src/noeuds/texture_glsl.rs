//! Fragment GLSL 450 écrit par l'utilisateur, traduit par naga.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    let mut def = NodeKindDef::new("texture.glsl", "GLSL", "Texture")
        .avec_entree_optionnelle("a", PortType::Texture)
        .avec_entree_optionnelle("b", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new(
            "code",
            "Code GLSL",
            ParamValue::Texte(
                "vec4 image(vec2 uv, float t) { return vec4(uv, 0.0, 1.0); }".into(),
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
