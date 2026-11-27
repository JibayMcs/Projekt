//! Lecture d'un fichier vidéo (décodage matériel si possible, dans un fil dédié).

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.video", "Vidéo", "Texture")
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(ParamDef::new("fichier", "Fichier vidéo (chemin relatif au projet)", ParamValue::Texte(String::new())))
        .avec_parametre(ParamDef::new("lecture", "Lecture", ParamValue::Bool(true)))
        .avec_parametre(ParamDef::new("boucle", "Boucle", ParamValue::Bool(true)))
        .avec_parametre(ParamDef::new("vitesse", "Vitesse (0 à 8)", ParamValue::Float(1.0)).plage(0.0, 8.0))
        .avec_parametre(
            ParamDef::new("decalage", "Décalage (secondes)", ParamValue::Float(0.0)).plage(-3600.0, 3600.0).unite("s"),
        )
        .avec_parametre(
            ParamDef::new("mode_temps", "Mode de temps", ParamValue::Int(0)).choix(&["Libre", "Calé sur l'horloge du projet"]),
        )
        .avec_parametre(
            ParamDef::new("ajustement", "Ajustement", ParamValue::Int(0)).choix(&["Remplir", "Tout montrer", "Étirer"]),
        )
        .avec_parametre(
            ParamDef::new("acceleration", "Accélérateur", ParamValue::Int(0))
                .choix(&["Auto", "NVDEC (CUDA)", "D3D11VA", "VAAPI", "Logiciel"]),
        )
}

definir_noeud!(definition);
