//! Caméra 3D : un nœud Canaux qui décrit une caméra orbitale (azimut, élévation, distance,
//! champ de vision, cible) et son mouvement automatique. Ses canaux pilotent les nœuds 3D
//! reliés à son entrée `camera` (relief, lidar), pour que plusieurs nœuds suivent la même vue.

use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

/// Ajoute les paramètres de caméra communs (Caméra 3D, Relief 3D, Lidar), dans le même ordre
/// et avec les mêmes identifiants : un nœud 3D lit les canaux de la Caméra 3D sous les
/// mêmes noms.
pub(crate) fn ajouter_parametres_camera(def: NodeKindDef) -> NodeKindDef {
    def.avec_parametre(
        ParamDef::new("azimut", "Azimut (-360 à 360 degrés)", ParamValue::Float(25.0))
            .plage(-360.0, 360.0)
            .unite("°"),
    )
    .avec_parametre(
        ParamDef::new("elevation", "Élévation (-89 à 89 degrés)", ParamValue::Float(20.0))
            .plage(-89.0, 89.0)
            .unite("°"),
    )
    .avec_parametre(ParamDef::new("distance", "Distance (0,1 à 100)", ParamValue::Float(3.0)).plage(0.1, 100.0))
    .avec_parametre(
        ParamDef::new("champ", "Champ de vision (5 à 120 degrés)", ParamValue::Float(45.0))
            .plage(5.0, 120.0)
            .unite("°"),
    )
    .avec_parametre(ParamDef::new("cible_x", "Cible X", ParamValue::Float(0.0)).plage(-100.0, 100.0))
    .avec_parametre(ParamDef::new("cible_y", "Cible Y", ParamValue::Float(0.0)).plage(-100.0, 100.0))
    .avec_parametre(ParamDef::new("cible_z", "Cible Z", ParamValue::Float(0.0)).plage(-100.0, 100.0))
    .avec_parametre(
        ParamDef::new(
            "rotation",
            "Rotation automatique (degrés par seconde)",
            ParamValue::Float(0.0),
        )
        .plage(-360.0, 360.0)
        .unite("°/s"),
    )
}

fn definition() -> NodeKindDef {
    let def = NodeKindDef::new("canaux.camera3d", "Caméra 3D", "Canaux").avec_canal("azimut").avec_canal("elevation").avec_canal("distance").avec_canal("champ").avec_canal("cible_x").avec_canal("cible_y").avec_canal("cible_z").avec_sortie("sortie", PortType::Canaux);
    ajouter_parametres_camera(def)
}

definir_noeud!(definition);
