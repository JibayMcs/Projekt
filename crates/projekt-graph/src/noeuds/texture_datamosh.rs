//! Datamosh : reproduit le datamoshing (suppression des images clés). L'image précédente
//! continue d'être déplacée par le mouvement de la nouvelle : les pixels « coulent ».

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.datamosh", "Datamosh", "Texture")
        .avec_entree("entree", PortType::Texture)
        // Vecteurs du codec (sortie « mouvement » du nœud Vidéo). Sans lien, le mouvement est
        // estimé sur GPU entre l'image courante et la précédente.
        .avec_entree_optionnelle("mouvement", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(
            ParamDef::new("figer", "Figer (0 = image normale, 1 = plus d'image clé)", ParamValue::Float(1.0))
                .plage(0.0, 1.0),
        )
        .avec_parametre(
            ParamDef::new("intensite", "Intensité du mouvement (0 à 2)", ParamValue::Float(1.0)).plage(0.0, 2.0),
        )
        .avec_parametre(
            ParamDef::new("amplification", "Amplification du mouvement (0 à 20)", ParamValue::Float(1.0))
                .plage(0.0, 20.0),
        )
        .avec_parametre(
            ParamDef::new("taille_blocs", "Taille des blocs", ParamValue::Int(0)).choix(&["8 x 8", "16 x 16"]),
        )
        // Résolution de l'image sur laquelle le mouvement est estimé (sans effet avec l'entrée
        // « mouvement »). 1/8 : estimation plus rapide et plus grossière.
        .avec_parametre(
            ParamDef::new("qualite_mouvement", "Qualité du mouvement", ParamValue::Int(0))
                .choix(&["1/4 (fin)", "1/8 (rapide)"]),
        )
        .avec_parametre(
            ParamDef::new("melange","Mélange avec l'image réelle (0 à 1)", ParamValue::Float(0.0)).plage(0.0, 1.0),
        )
        .avec_parametre(
            ParamDef::new("injection", "Injection de blocs de l'image courante (probabilité)", ParamValue::Float(0.0))
                .plage(0.0, 1.0),
        )
        .avec_parametre(
            ParamDef::new("lissage", "Lissage du mouvement estimé (0 à 1)", ParamValue::Float(0.5)).plage(0.0, 1.0),
        )
        // Tant que c'est vrai, l'image courante est réinjectée (image clé) : à piloter par une
        // impulsion, par exemple un kick.
        .avec_parametre(ParamDef::new("reinitialiser", "Réinitialiser (image clé)", ParamValue::Bool(false)))
}

definir_noeud!(definition);
