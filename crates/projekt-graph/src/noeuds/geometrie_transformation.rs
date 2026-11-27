//! Transformation 3D : position, rotation et échelle d'une géométrie. Les sommets ne sont
//! pas copiés : la transformation s'applique à la matrice de chaque instance.

use super::geometrie_commun::{avec_apercu, flottant, nouveau};
use crate::{NodeKindDef, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    avec_apercu(
        nouveau("geometrie.transformation", "Transformation 3D")
            .avec_entree("entree", PortType::Geometrie)
            .avec_parametre(flottant("position_x", "Position X", 0.0, -1000.0, 1000.0))
            .avec_parametre(flottant("position_y", "Position Y", 0.0, -1000.0, 1000.0))
            .avec_parametre(flottant("position_z", "Position Z", 0.0, -1000.0, 1000.0))
            .avec_parametre(flottant("rotation_x", "Rotation X (degrés)", 0.0, -3600.0, 3600.0).unite("°"))
            .avec_parametre(flottant("rotation_y", "Rotation Y (degrés)", 0.0, -3600.0, 3600.0).unite("°"))
            .avec_parametre(flottant("rotation_z", "Rotation Z (degrés)", 0.0, -3600.0, 3600.0).unite("°"))
            .avec_parametre(flottant("echelle", "Échelle uniforme", 1.0, -1000.0, 1000.0))
            .avec_parametre(flottant("echelle_x", "Échelle X", 1.0, -1000.0, 1000.0))
            .avec_parametre(flottant("echelle_y", "Échelle Y", 1.0, -1000.0, 1000.0))
            .avec_parametre(flottant("echelle_z", "Échelle Z", 1.0, -1000.0, 1000.0)),
    )
}

definir_noeud!(definition);
