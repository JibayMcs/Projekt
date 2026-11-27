//! Image PNG, JPEG ou WebP lue depuis un fichier.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.image", "Image", "Texture")
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("fichier", "Fichier (PNG, JPEG, WebP ; chemin relatif au projet)", ParamValue::Texte(String::new())))
        .avec_parametre(
            ParamDef::new("ajustement", "Ajustement", ParamValue::Int(0)).choix(&["Remplir", "Tout montrer", "Étirer"]),
        )
}

definir_noeud!(definition);
