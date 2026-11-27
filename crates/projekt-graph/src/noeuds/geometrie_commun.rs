//! Briques communes aux nœuds Géométrie (ce fichier ne déclare aucun nœud) : la sortie
//! `apercu` (texture), ses paramètres et la couleur d'instance.
//!
//! Chaque nœud Géométrie dessine son résultat (ombré ou fil de fer, en rotation lente) dans
//! une petite texture, que l'éditeur montre sur le nœud comme pour un nœud Texture. La
//! résolution par défaut est donc fixée à 256 x 256 en 8 bits : un aperçu n'a pas besoin
//! de la résolution du projet.

use crate::resolution::{PARAM_FORMAT, PARAM_HAUTEUR, PARAM_LARGEUR, PARAM_RESOLUTION};
use crate::{ModeResolution, NodeKindDef, ParamDef, ParamValue, PortType};

/// Nom de la sortie Geometrie de tous les nœuds Géométrie.
pub(crate) const SORTIE: &str = "sortie";

/// Ajoute la sortie `geometrie` (déjà ajoutée par l'appelant), la sortie `apercu` et les
/// paramètres de l'aperçu, à la suite des paramètres du nœud.
pub(crate) fn avec_apercu(def: NodeKindDef) -> NodeKindDef {
    def.avec_sortie("apercu", PortType::Texture)
        .avec_parametre(ParamDef::new("apercu_mode", "Aperçu", ParamValue::Int(0)).choix(&["Ombré", "Fil de fer"]))
        .avec_parametre(
            ParamDef::new(PARAM_RESOLUTION, "Résolution de l'aperçu", ParamValue::Int(ModeResolution::Fixee as i32))
                .choix(&["Héritée de l'entrée", "Projet", "Fixée"]),
        )
        .avec_parametre(ParamDef::new(PARAM_LARGEUR, "Largeur de l'aperçu", ParamValue::Int(256)).plage(1.0, 8192.0).unite("px"))
        .avec_parametre(ParamDef::new(PARAM_HAUTEUR, "Hauteur de l'aperçu", ParamValue::Int(256)).plage(1.0, 8192.0).unite("px"))
        .avec_parametre(
            ParamDef::new(PARAM_FORMAT, "Format de l'aperçu", ParamValue::Int(1)).choix(&["RGBA 16 bits flottant", "RGBA 8 bits"]),
        )
}

/// Nœud Géométrie sans entrée Geometrie : sorties `sortie` (Geometrie) et `apercu`.
pub(crate) fn nouveau(id: &str, nom: &str) -> NodeKindDef {
    NodeKindDef::new(id, nom, "Geometrie").avec_sortie(SORTIE, PortType::Geometrie)
}

/// Un flottant borné.
pub(crate) fn flottant(id: &str, libelle: &str, defaut: f32, min: f32, max: f32) -> ParamDef {
    ParamDef::new(id, libelle, ParamValue::Float(defaut)).plage(min, max)
}

/// Un entier borné.
pub(crate) fn entier(id: &str, libelle: &str, defaut: i32, min: i32, max: i32) -> ParamDef {
    ParamDef::new(id, libelle, ParamValue::Int(defaut)).plage(min as f32, max as f32)
}
