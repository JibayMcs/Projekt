//! Lumière : ambiante, directionnelle (soleil) ou ponctuelle, avec couleur et intensité.
//! Sa sortie se relie à une entrée `lumiere` du nœud Rendu 3D.

use super::geometrie_commun::{SORTIE, flottant};
use crate::{NodeKindDef, ParamDef, ParamValue, PortType, definir_noeud};

fn definition() -> NodeKindDef {
    NodeKindDef::new("geometrie.lumiere", "Lumière", "Geometrie")
        .avec_sortie(SORTIE, PortType::Geometrie)
        .avec_parametre(ParamDef::new("genre", "Genre", ParamValue::Int(1)).choix(&["Ambiante", "Directionnelle", "Ponctuelle"]))
        .avec_parametre(ParamDef::new("couleur", "Couleur", ParamValue::Couleur([1.0, 1.0, 1.0, 1.0])))
        .avec_parametre(flottant("intensite", "Intensité", 1.0, 0.0, 1000.0))
        .avec_parametre(
            ParamDef::new("direction", "Direction des rayons (directionnelle)", ParamValue::Vec3([-0.4, -0.7, -0.6]))
                .plage(-1000.0, 1000.0),
        )
        .avec_parametre(
            ParamDef::new("position", "Position (ponctuelle)", ParamValue::Vec3([3.0, 3.0, 3.0])).plage(-10000.0, 10000.0),
        )
        .avec_parametre(flottant("portee", "Portée (ponctuelle : intensité divisée par deux)", 10.0, 0.01, 10000.0))
}

definir_noeud!(definition);
