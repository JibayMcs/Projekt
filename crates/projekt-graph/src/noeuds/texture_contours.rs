//! Contours : bords (Sobel) ou lignes de niveau de la luminance, en couleur choisie.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("texture.contours", "Contours", "Texture")
        .avec_entree("entree", PortType::Texture)
        .avec_sortie("sortie", PortType::Texture)
        .avec_parametre(
            ParamDef::new("mode", "Mode", ParamValue::Int(0)).choix(&["Bords (Sobel)", "Lignes de niveau"]),
        )
        .avec_parametre(ParamDef::new("epaisseur", "Épaisseur (pixels)", ParamValue::Float(1.0)).plage(0.5, 8.0))
        .avec_parametre(ParamDef::new("seuil", "Seuil des bords (0 à 1)", ParamValue::Float(0.2)).plage(0.0, 1.0))
        .avec_parametre(ParamDef::new("niveaux", "Nombre de lignes de niveau", ParamValue::Int(8)).plage(1.0, 64.0))
        .avec_parametre(
            ParamDef::new("defilement", "Défilement (niveaux par seconde)", ParamValue::Float(0.0)).plage(-10.0, 10.0),
        )
        .avec_parametre(ParamDef::new("couleur", "Couleur des traits", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0])))
        .avec_parametre(ParamDef::new("fond", "Couleur de fond", ParamValue::Couleur([0.0, 0.0, 0.0, 1.0])))
}

definir_noeud!(definition);
